//! The worker protocol: frames, the version-first handshake, the requests a
//! client sends and the replies a worker answers, and the worker's exit codes
//! and life-pipe descriptor (the meshing plan's C9; PRD
//! `docs/prds/fea-on-the-core.md` 5.2).
//!
//! A frame is its payload's length as a little-endian `u32`, then the payload
//! in bincode 1.3's fixed-width little-endian encoding, at most
//! [`MAX_FRAME_BYTES`] long. The client writes a [`Hello`], the worker
//! answers one [`HandshakeReply`], then each [`Request`] is answered by one
//! [`Reply`]. What a frame carries is [`crate::wire`]'s mirror types.

use std::fmt;
use std::io::{self, Read, Write};

use bincode::Options;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::wire::{MeshErrorWire, MeshReportWire, MeshRequestWire};

/// The protocol's version, raised whenever a frame's layout changes.
/// Distinct from [`crate::MESH_PIPELINE_VERSION`], which versions what a
/// mesh request produces.
pub const PROTOCOL_VERSION: u32 = 1;

/// The largest payload a frame may carry, in bytes. A length prefix above it
/// is refused before anything is allocated for the payload.
pub const MAX_FRAME_BYTES: u32 = 1 << 30;

/// The descriptor a worker inherits the read end of its life pipe on. The
/// client holds the only write end; when the client's process ends, by any
/// route, the pipe reads end-of-file and the worker ends itself.
pub const LIFE_PIPE_FD: i32 = 3;

// The worker's exit codes. Each is outside sysexits (64–78), Rust's panic
// code (101) and the shell's 126, 127 and 128+n, so a status names its cause.

/// A worker ended by end-of-file on its life pipe: its client is gone.
pub const LIFE_PIPE_EXIT_CODE: i32 = 87;
/// A worker started without a life pipe on [`LIFE_PIPE_FD`], which refuses to
/// serve, since nothing would end it when its client ends.
pub const NO_LIFE_PIPE_EXIT_CODE: i32 = 88;
/// A worker whose gmsh became unavailable during a request; it exits rather
/// than answer, so its client starts a fresh worker.
pub const GMSH_UNAVAILABLE_EXIT_CODE: i32 = 89;
/// A worker that read a request it could not decode, or could not set up its
/// protocol stream.
pub const BAD_FRAME_EXIT_CODE: i32 = 90;

/// Bytes in a frame's length prefix.
const PREFIX_BYTES: usize = 4;

/// Why a frame could not be read or written.
#[derive(Debug, Clone, PartialEq)]
pub enum FrameError {
    /// The stream ended cleanly, before the first byte of a frame.
    EndOfStream,
    /// The stream ended `read` bytes into a part of a frame `expected` bytes
    /// long: the length prefix, or the payload it announced.
    Truncated { expected: usize, read: usize },
    /// A payload of `len` bytes, over the cap of `cap`.
    TooLong { len: u64, cap: u32 },
    /// The stream failed.
    Io(String),
    /// The payload is not a value of the expected type.
    Decode(String),
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EndOfStream => f.write_str("the stream ended before a frame"),
            Self::Truncated { expected, read } => write!(
                f,
                "the stream ended {read} bytes into a frame part of {expected} bytes"
            ),
            Self::TooLong { len, cap } => {
                write!(f, "a frame of {len} bytes is over the cap of {cap} bytes")
            }
            Self::Io(error) => write!(f, "the stream failed: {error}"),
            Self::Decode(error) => write!(f, "the frame did not decode: {error}"),
        }
    }
}

impl std::error::Error for FrameError {}

impl From<io::Error> for FrameError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

/// bincode 1.3's fixed-width little-endian encoding (what
/// `bincode::serialize` writes), limited to the frame cap.
fn codec() -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_little_endian()
        .with_limit(u64::from(MAX_FRAME_BYTES))
}

fn codec_error(error: bincode::ErrorKind) -> FrameError {
    match error {
        bincode::ErrorKind::Io(error) => FrameError::Io(error.to_string()),
        other => FrameError::Decode(other.to_string()),
    }
}

/// `value` as one whole frame: its length prefix, then its payload.
fn encode_frame<T: Serialize>(value: &T) -> Result<Vec<u8>, FrameError> {
    let len = codec()
        .serialized_size(value)
        .map_err(|error| codec_error(*error))?;
    let cap = MAX_FRAME_BYTES;
    let prefix = match u32::try_from(len) {
        Ok(prefix) if prefix <= cap => prefix,
        _ => return Err(FrameError::TooLong { len, cap }),
    };
    let mut frame = Vec::with_capacity(PREFIX_BYTES + payload_len(prefix.to_le_bytes())?);
    frame.extend_from_slice(&prefix.to_le_bytes());
    codec()
        .serialize_into(&mut frame, value)
        .map_err(|error| codec_error(*error))?;
    Ok(frame)
}

/// Writes `value` as one frame and flushes it.
pub fn write_frame<T: Serialize>(writer: &mut impl Write, value: &T) -> Result<(), FrameError> {
    writer.write_all(&encode_frame(value)?)?;
    writer.flush()?;
    Ok(())
}

/// The payload length a frame's prefix announces, refused over the cap.
pub fn payload_len(prefix: [u8; PREFIX_BYTES]) -> Result<usize, FrameError> {
    let len = u32::from_le_bytes(prefix);
    let cap = MAX_FRAME_BYTES;
    if len > cap {
        return Err(FrameError::TooLong {
            len: u64::from(len),
            cap,
        });
    }
    Ok(len as usize)
}

/// Fills `buf` from `reader`, returning how many bytes it read before the
/// stream ended (all of them unless it ended first).
fn read_full(reader: &mut impl Read, buf: &mut [u8]) -> Result<usize, FrameError> {
    let mut read = 0;
    while read < buf.len() {
        match reader.read(&mut buf[read..]) {
            Ok(0) => break,
            Ok(n) => read += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(read)
}

/// Reads one frame's payload. A stream that ends before the frame's first
/// byte is [`FrameError::EndOfStream`]; one that ends inside it is
/// [`FrameError::Truncated`].
fn read_payload(reader: &mut impl Read) -> Result<Vec<u8>, FrameError> {
    let mut prefix = [0; PREFIX_BYTES];
    match read_full(reader, &mut prefix)? {
        0 => return Err(FrameError::EndOfStream),
        PREFIX_BYTES => {}
        read => {
            return Err(FrameError::Truncated {
                expected: PREFIX_BYTES,
                read,
            });
        }
    }
    let expected = payload_len(prefix)?;
    let mut payload = vec![0; expected];
    let read = read_full(reader, &mut payload)?;
    if read < expected {
        return Err(FrameError::Truncated { expected, read });
    }
    Ok(payload)
}

/// A payload as a `T`, refusing bytes left over after it.
pub fn decode_payload<T: DeserializeOwned>(payload: &[u8]) -> Result<T, FrameError> {
    codec()
        .deserialize(payload)
        .map_err(|error| codec_error(*error))
}

/// Reads one frame as a `T`.
pub fn read_frame<T: DeserializeOwned>(reader: &mut impl Read) -> Result<T, FrameError> {
    decode_payload(&read_payload(reader)?)
}

/// The client's first frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol_version: u32,
}

/// The worker's answer to [`Hello`].
///
/// INVARIANT (version first): `protocol_version` is the payload's first four
/// bytes in every protocol version, whatever follows it, so a client reads
/// another version's reply as a version mismatch rather than a garbled frame
/// ([`decode_handshake_reply`]). Never move it, and never put a field before
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandshakeReply {
    pub protocol_version: u32,
    pub answer: HandshakeAnswer,
}

/// Whether the worker can serve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HandshakeAnswer {
    /// gmsh is initialised and the worker serves requests.
    Ready {
        /// The gmsh version the worker was built against.
        gmsh_version: String,
        /// Whether the worker honours a request's fault and answers probes.
        fault_injection: bool,
    },
    /// gmsh could not be initialised; the worker exits after answering.
    Unavailable { reason: String },
}

/// A handshake reply, read version first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionedReply {
    /// A reply in this protocol version.
    Current(HandshakeReply),
    /// A reply in another protocol version, whose rest is not read.
    Other { protocol_version: u32 },
}

/// Reads a handshake reply's version first, and the rest only when the
/// version is [`PROTOCOL_VERSION`].
pub fn decode_handshake_reply(payload: &[u8]) -> Result<VersionedReply, FrameError> {
    let Some(version) = payload.first_chunk::<4>() else {
        return Err(FrameError::Truncated {
            expected: 4,
            read: payload.len(),
        });
    };
    let protocol_version = u32::from_le_bytes(*version);
    if protocol_version != PROTOCOL_VERSION {
        return Ok(VersionedReply::Other { protocol_version });
    }
    decode_payload(payload).map(VersionedReply::Current)
}

/// What a client asks a worker after the handshake.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Request {
    /// Mesh this request, or inject its fault instead.
    Mesh { request: MeshRequestWire },
    /// Report gmsh's options and model as they stand (fault-injection
    /// workers only).
    Probe,
}

/// A worker's answer to one [`Request`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Reply {
    Meshed(MeshReportWire),
    Refused(MeshErrorWire),
    Probed(ProbeReport),
    /// A worker built without `fault-injection` does not answer probes.
    ProbeNotBuilt,
}

/// gmsh's state between requests: the options a request writes and the
/// size of the model, which every request must leave as it found them
/// (PRD §6 invariant 2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProbeReport {
    /// Each option a request writes, with its value.
    pub options: Vec<(String, f64)>,
    /// The model's entity count per dimension, 0 to 3.
    pub entities_by_dim: [usize; 4],
    /// The model's node count.
    pub nodes: usize,
}

/// `value` written as one frame and read back, through the codec every
/// frame uses. The round trip the wire forms' tests put each value through.
#[cfg(test)]
pub(crate) fn through_bytes<T: Serialize + DeserializeOwned>(value: &T) -> T {
    let mut stream = Vec::new();
    write_frame(&mut stream, value).expect("a wire form is written as a frame");
    let mut unread = stream.as_slice();
    let back = read_frame(&mut unread).expect("a wire form is read back from its frame");
    assert!(unread.is_empty(), "one frame holds the whole value");
    back
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use reify_ir::{
        ElementOrderTag, EntityRef, MeshIdentity, MeshStage, VolumeConnectivity, VolumeMesh,
    };
    use reify_test_support::mesh_fixtures::tessellated_box_body;
    use serde::Serialize;

    use super::*;
    use crate::wire::{MeshErrorWire, MeshReportWire, MeshRequestWire};
    use crate::{Fault, MeshReport, MeshRequest, SizePolicy};

    fn mesh_request(fault: Option<Fault>) -> Request {
        Request::Mesh {
            request: MeshRequestWire::from(&MeshRequest {
                body: Arc::new(tessellated_box_body(0.5, 0.25, 0.125)),
                size: SizePolicy::User { h: 0.0625 },
                order: ElementOrderTag::P2,
                budget: 4_321,
                fault,
            }),
        }
    }

    fn meshed() -> Reply {
        Reply::Meshed(
            MeshReportWire::try_from(MeshReport {
                volume: VolumeMesh {
                    vertices: vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0],
                    connectivity: VolumeConnectivity::Tet {
                        indices: vec![0, 1, 0, 1],
                        order: ElementOrderTag::P1,
                    },
                    normals: None,
                    boundary: None,
                },
                identity: MeshIdentity {
                    node_entity: BTreeMap::from([
                        (0, EntityRef::Vertex(1)),
                        (1, EntityRef::Edge(2)),
                    ]),
                    face_triangles: vec![vec![[0, 1, 0]]],
                },
                h: 0.0625,
                estimated_tets: 17,
            })
            .expect("no boundary attribution"),
        )
    }

    fn frame<T: Serialize>(value: &T) -> Vec<u8> {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, value).expect("a frame writes into a Vec");
        bytes
    }

    #[test]
    fn a_frame_is_its_little_endian_length_then_its_bincode_payload() {
        let request = mesh_request(Some(Fault::Hang));
        let bytes = frame(&request);
        let len = u32::from_le_bytes(bytes[..4].try_into().expect("a 4-byte prefix"));
        assert_eq!(len as usize, bytes.len() - 4);
        let payload: Request = bincode::deserialize(&bytes[4..]).expect("a bincode 1.3 payload");
        assert_eq!(payload, request);
        assert_eq!(read_frame::<Request>(&mut &bytes[..]), Ok(request));
    }

    #[test]
    fn a_truncated_frame_is_an_error() {
        let bytes = frame(&mesh_request(None));
        let len = bytes.len() - 4;
        assert_eq!(
            read_frame::<Request>(&mut &bytes[..2]),
            Err(FrameError::Truncated {
                expected: 4,
                read: 2
            })
        );
        assert_eq!(
            read_frame::<Request>(&mut &bytes[..bytes.len() - 3]),
            Err(FrameError::Truncated {
                expected: len,
                read: len - 3
            })
        );
        // An empty stream is its end, which the worker parks on and the
        // client calls a loss; it is not a truncated frame.
        assert_eq!(
            read_frame::<Request>(&mut &[][..]),
            Err(FrameError::EndOfStream)
        );
        for error in [
            FrameError::Truncated {
                expected: 4,
                read: 2,
            },
            FrameError::TooLong {
                len: 4_000_000_001,
                cap: 3_999,
            },
        ] {
            let text = error.to_string();
            for value in match &error {
                FrameError::Truncated { expected, read } => vec![*expected as u64, *read as u64],
                FrameError::TooLong { len, cap } => vec![*len, *cap as u64],
                _ => unreachable!(),
            } {
                assert!(text.contains(&value.to_string()), "{text:?} names {value}");
            }
        }
    }

    #[test]
    fn a_length_over_the_cap_is_refused_before_allocating() {
        // Only the prefix is there: reading the payload would be Truncated.
        let prefix = (MAX_FRAME_BYTES + 1).to_le_bytes();
        assert_eq!(
            read_frame::<Request>(&mut &prefix[..]),
            Err(FrameError::TooLong {
                len: u64::from(MAX_FRAME_BYTES) + 1,
                cap: MAX_FRAME_BYTES
            })
        );
    }

    #[test]
    fn every_request_and_reply_round_trips() {
        let requests = [
            mesh_request(None),
            mesh_request(Some(Fault::Segv)),
            Request::Probe,
        ];
        let replies = [
            meshed(),
            Reply::Refused(
                MeshErrorWire::try_from(crate::MeshError::Geometry {
                    stage: MeshStage::Surface,
                    message: "no".to_string(),
                })
                .expect("a worker's answer"),
            ),
            Reply::Probed(ProbeReport {
                options: vec![
                    ("Mesh.MeshSizeMax".to_string(), 1.0e22),
                    ("Mesh.Algorithm3D".to_string(), 1.0),
                ],
                entities_by_dim: [0, 1, 2, 3],
                nodes: 5,
            }),
            Reply::ProbeNotBuilt,
        ];
        let hello = Hello {
            protocol_version: PROTOCOL_VERSION,
        };
        let handshakes = [
            HandshakeReply {
                protocol_version: PROTOCOL_VERSION,
                answer: HandshakeAnswer::Ready {
                    gmsh_version: "4.15.2".to_string(),
                    fault_injection: true,
                },
            },
            HandshakeReply {
                protocol_version: PROTOCOL_VERSION,
                answer: HandshakeAnswer::Unavailable {
                    reason: "gmsh::initialize failed".to_string(),
                },
            },
        ];

        // One stream, frame after frame, as a worker's pipe carries them.
        let mut stream = frame(&hello);
        for value in &requests {
            stream.extend(frame(value));
        }
        for value in &replies {
            stream.extend(frame(value));
        }
        for value in &handshakes {
            stream.extend(frame(value));
        }
        let reader = &mut &stream[..];
        assert_eq!(read_frame::<Hello>(reader), Ok(hello));
        for value in requests {
            assert_eq!(read_frame::<Request>(reader), Ok(value));
        }
        for value in replies {
            assert_eq!(read_frame::<Reply>(reader), Ok(value));
        }
        for value in handshakes {
            assert_eq!(read_frame::<HandshakeReply>(reader), Ok(value));
        }
        assert_eq!(read_frame::<Request>(reader), Err(FrameError::EndOfStream));
    }

    /// A later protocol's handshake reply: the version first, then a layout
    /// this protocol does not know.
    #[derive(Serialize)]
    struct LaterHandshakeReply {
        protocol_version: u32,
        answer: u8,
        gmsh_version: String,
        capabilities: Vec<u64>,
        extra: (bool, f64),
    }

    #[test]
    fn a_ready_from_another_protocol_version_still_yields_its_version() {
        let later = frame(&LaterHandshakeReply {
            protocol_version: PROTOCOL_VERSION + 6,
            answer: 9,
            gmsh_version: "5.0.0".to_string(),
            capabilities: vec![1, 2, 3],
            extra: (true, 0.5),
        });
        let payload = read_payload(&mut &later[..]).expect("a whole frame");
        assert_eq!(
            decode_handshake_reply(&payload),
            Ok(VersionedReply::Other {
                protocol_version: PROTOCOL_VERSION + 6
            })
        );

        let ready = HandshakeReply {
            protocol_version: PROTOCOL_VERSION,
            answer: HandshakeAnswer::Ready {
                gmsh_version: "4.15.2".to_string(),
                fault_injection: false,
            },
        };
        let payload = read_payload(&mut &frame(&ready)[..]).expect("a whole frame");
        assert_eq!(
            decode_handshake_reply(&payload),
            Ok(VersionedReply::Current(ready))
        );
    }
}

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
                    node_entity: BTreeMap::from([(0, EntityRef::Vertex(1)), (1, EntityRef::Edge(2))]),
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
        let requests = [mesh_request(None), mesh_request(Some(Fault::Segv)), Request::Probe];
        let replies = [
            meshed(),
            Reply::Refused(MeshErrorWire::try_from(crate::MeshError::Geometry {
                stage: MeshStage::Surface,
                message: "no".to_string(),
            })
            .expect("a worker's answer")),
            Reply::Probed(ProbeReport {
                options: vec![("Mesh.MeshSizeMax".to_string(), 1.0e22), ("Mesh.Algorithm3D".to_string(), 1.0)],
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

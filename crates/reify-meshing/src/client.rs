#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::fs::Permissions;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::StartError;

    fn tempdir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("reify-meshing-discovery-")
            .tempdir()
            .expect("a temporary directory")
    }

    fn file(dir: &Path, name: &str, mode: u32) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").expect("write a fixture");
        std::fs::set_permissions(&path, Permissions::from_mode(mode)).expect("chmod a fixture");
        path
    }

    #[test]
    fn the_variable_names_the_worker_when_set() {
        let dir = tempdir();
        let named = file(dir.path(), "named-worker", 0o755);
        file(dir.path(), WORKER_BINARY_NAME, 0o755);
        let current_exe = dir.path().join("reify");
        assert_eq!(
            discover_worker(Some(named.as_os_str()), &current_exe),
            Ok(named)
        );
    }

    #[test]
    fn the_sibling_of_the_running_binary_is_the_fallback() {
        let dir = tempdir();
        let sibling = file(dir.path(), WORKER_BINARY_NAME, 0o755);
        let current_exe = dir.path().join("reify");
        for variable in [None, Some(OsStr::new(""))] {
            assert_eq!(
                discover_worker(variable, &current_exe),
                Ok(sibling.clone()),
                "with the variable {variable:?}"
            );
        }
    }

    #[test]
    fn no_worker_lists_every_path_tried() {
        let dir = tempdir();
        let current_exe = dir.path().join("reify");
        let sibling = dir.path().join(WORKER_BINARY_NAME);
        assert_eq!(
            discover_worker(None, &current_exe),
            Err(StartError::NotFound {
                tried: vec![sibling.clone()]
            })
        );

        // A file no one may execute is not a worker.
        let plain = file(dir.path(), "plain", 0o644);
        assert_eq!(
            discover_worker(Some(plain.as_os_str()), &current_exe),
            Err(StartError::NotFound { tried: vec![plain] })
        );

        // A worker the variable names but that is missing is reported, not
        // replaced by the sibling.
        file(dir.path(), WORKER_BINARY_NAME, 0o755);
        let missing = dir.path().join("missing-worker");
        assert_eq!(
            discover_worker(Some(missing.as_os_str()), &current_exe),
            Err(StartError::NotFound {
                tried: vec![missing]
            })
        );
    }
}

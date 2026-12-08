//! Temp exports survive asynchronous host imports. Live clips/COM objects hold read leases.
use std::fs::{File, OpenOptions};
use std::path::Path;
use std::time::{Duration, SystemTime};

pub fn lease(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1); // FILE_SHARE_READ: never delete or rewrite a live export.
    }
    options.open(path)
}

pub fn cleanup(directory: &Path, now: SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten().take(4096) {
        if removed >= 32 {
            break;
        }
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("ACID-") || !name.ends_with(".mid") {
            continue;
        }
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !metadata.file_type().is_file() {
            continue;
        }
        let old = metadata
            .modified()
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age >= Duration::from_secs(7 * 86400));
        if !old {
            continue;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Exclude active readers, including another plugin instance or retained IDataObject.
            // This guard allows deletion but prevents a new reader racing the cleanup.
            let Ok(_guard) = OpenOptions::new().read(true).share_mode(4).open(&path) else {
                continue;
            };
            if std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn cleanup_preserves_active_exports_and_unrelated_files() {
        let dir = std::env::temp_dir().join(format!("acid-cleanup-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let active = dir.join("ACID-active.mid");
        let old = dir.join("ACID-old.mid");
        let unrelated = dir.join("song.mid");
        for path in [&active, &old, &unrelated] {
            std::fs::write(path, b"test").unwrap();
        }
        let guard = lease(&active).unwrap();
        let future = SystemTime::now() + Duration::from_secs(8 * 86400);
        assert_eq!(cleanup(&dir, future), 1);
        assert!(active.is_file() && unrelated.is_file());
        drop(guard);
        assert_eq!(cleanup(&dir, future), 1);
        std::fs::remove_file(unrelated).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}

use std::{
    fs::{self, File, OpenOptions},
    io,
    path::PathBuf,
};

pub(crate) const APP_ID: &str = "com.fabia.messenger-desktop";

pub(crate) struct Paths {
    pub root: PathBuf,
    _lock: File,
}

impl Paths {
    pub fn acquire() -> io::Result<Self> {
        // Explicit isolation for manual tests/benchmarks. Never copy a live profile.
        let root = match std::env::var_os("MESSENGER_DATA_DIR") {
            Some(path) => {
                let path = PathBuf::from(path);
                if !path.is_absolute() {
                    return Err(io::Error::other("Test data directory must be absolute"));
                }
                path
            }
            None => crate::platform::data_root()?,
        };
        Self::lock(root)
    }

    fn lock(root: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(root.join("native-instance.lock"))?;
        lock.try_lock().map_err(io::Error::other)?;
        Ok(Self { root, _lock: lock })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_lock_excludes_a_second_instance_without_changing_site_data() {
        let root = std::env::temp_dir().join(format!(
            "messenger-lock-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first = Paths::lock(root.clone()).unwrap();
        fs::write(root.join("site-data-sentinel"), "preserve me").unwrap();
        assert!(Paths::lock(root.clone()).is_err());
        drop(first);
        let second = Paths::lock(root.clone()).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("site-data-sentinel")).unwrap(),
            "preserve me"
        );
        drop(second);
        fs::remove_dir_all(root).unwrap();
    }
}

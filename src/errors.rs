use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

static LOG: OnceLock<Mutex<PathBuf>> = OnceLock::new();
const MAX_LOG_BYTES: u64 = 256 * 1024;

pub(crate) fn init(root: &Path) {
    let dir = root.join("logs");
    if fs::create_dir_all(&dir).is_ok() {
        let _ = LOG.set(Mutex::new(dir.join("errors.log")));
    }
}

fn append_log(path: &Path, message: &str) -> io::Result<()> {
    if fs::metadata(path).is_ok_and(|m| m.len() >= MAX_LOG_BYTES) {
        let backup = path.with_extension("previous.log");
        if backup.exists() {
            fs::remove_file(&backup)?;
        }
        fs::rename(path, backup)?;
    }
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    writeln!(
        OpenOptions::new().create(true).append(true).open(path)?,
        "[{timestamp}] {message}"
    )
}

// Only static, non-sensitive messages cross this interface.
pub(crate) fn record(message: &'static str) {
    eprintln!("{message}");
    if let Some(log) = LOG.get()
        && let Ok(path) = log.lock()
        && append_log(&path, message).is_err()
    {
        eprintln!("Diagnostic log unavailable.");
    }
}

pub(crate) fn report(message: &'static str) {
    record(message);
    crate::platform::warning(message);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_log_appends_and_rotates() {
        let dir = std::env::temp_dir().join(format!(
            "messenger-log-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("errors.log");
        append_log(&path, "First failure").unwrap();
        append_log(&path, "Załącznik — second failure").unwrap();
        let contents = fs::read_to_string(&path).unwrap();
        let lines: Vec<_> = contents.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("First failure"));
        assert!(lines[1].ends_with("Załącznik — second failure"));
        fs::write(&path, vec![b'x'; MAX_LOG_BYTES as usize]).unwrap();
        append_log(&path, "After rotation").unwrap();
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .ends_with("After rotation\n")
        );
        assert_eq!(
            fs::metadata(path.with_extension("previous.log"))
                .unwrap()
                .len(),
            MAX_LOG_BYTES
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

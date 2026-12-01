use crate::errors;

#[cfg(windows)]
pub(crate) type ActiveDownloads = std::rc::Rc<std::cell::RefCell<Vec<std::path::PathBuf>>>;

#[cfg(windows)]
pub(crate) struct Reservation {
    pub path: std::path::PathBuf,
    active: ActiveDownloads,
}

#[cfg(windows)]
impl Reservation {
    pub fn new(suggested: &std::path::Path, active: &ActiveDownloads) -> std::io::Result<Self> {
        // Callers share one UI-thread registry across all views. No COM calls
        // while it is borrowed. This is not an OS-atomic file reservation.
        let path = available_destination(suggested, &active.borrow())?;
        active.borrow_mut().push(path.clone());
        Ok(Self {
            path,
            active: active.clone(),
        })
    }
}

#[cfg(windows)]
impl Drop for Reservation {
    fn drop(&mut self) {
        self.active.borrow_mut().retain(|path| path != &self.path);
    }
}

#[cfg(windows)]
pub(crate) fn available_destination(
    suggested: &std::path::Path,
    active: &[std::path::PathBuf],
) -> std::io::Result<std::path::PathBuf> {
    use std::{ffi::OsString, io};
    if !suggested.is_absolute() {
        return Err(io::Error::other("Download path must be absolute"));
    }
    let parent = suggested
        .parent()
        .ok_or_else(|| io::Error::other("Missing download directory"))?
        .canonicalize()?;
    // Chromium's download path validation rejects the verbatim prefix emitted
    // by std::fs::canonicalize (FILE_FAILED). Preserve resolved parent identity
    // but pass an ordinary Win32 disk/UNC path to the native download API.
    let parent = crate::platform::normal_path(&parent);
    let name = suggested
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::other("Invalid download name"))?;
    // Reject Win32 aliases, alternate data streams and device names. WebView2
    // normally sanitizes these, but our collision check must not assume it.
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if name.ends_with([' ', '.'])
        || name.contains(':')
        || matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            base.strip_prefix(prefix).is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
    {
        return Err(io::Error::other("Unsafe Windows download name"));
    }
    let suggested = parent.join(name);
    let stem = suggested
        .file_stem()
        .ok_or_else(|| io::Error::other("Missing download filename"))?;
    for number in 0..10_000 {
        let candidate = if number == 0 {
            suggested.to_owned()
        } else {
            let mut name = OsString::from(stem);
            name.push(format!(" ({number})"));
            if let Some(ext) = suggested.extension() {
                name.push(".");
                name.push(ext);
            }
            suggested.with_file_name(name)
        };
        if !active
            .iter()
            .any(|path| crate::platform::same_path(path, &candidate))
            && !candidate.try_exists()?
        {
            return Ok(candidate);
        }
    }
    Err(io::Error::other("Too many filename collisions"))
}

pub(crate) fn blob_script(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    if crate::navigation::destination(&url) != crate::navigation::Destination::Blob {
        return None;
    }
    let escaped = serde_json::to_string(url.as_str()).ok()?;
    Some(format!(
        r#"(() => {{ const a = document.createElement('a'); a.href = {escaped}; a.download = ''; document.documentElement.appendChild(a); a.click(); a.remove(); }})();"#
    ))
}

pub(crate) fn start_blob(webview: &wry::WebView, url: &str) {
    let Ok(document) = webview.url() else {
        return;
    };
    let Ok(document) = serde_json::to_string(&document) else {
        return;
    };
    if let Some(script) = blob_script(url)
        && webview
            .evaluate_script(&format!("if (location.href === {document}) {{ {script} }}"))
            .is_err()
    {
        errors::report("Could not request the attachment download. Please try again.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blobs_are_escaped_and_other_protocols_rejected() {
        assert!(blob_script("https://example.com/").is_none());
        let script = blob_script("blob:https://www.messenger.com/id\";alert(1)//").unwrap();
        assert!(script.contains(r#"id\";alert"#));
        assert!(script.contains("a.download = ''"));
        assert!(!script.contains("fetch("));
    }

    #[cfg(windows)]
    #[test]
    fn duplicate_names_keep_unicode_extensions_and_inflight_files() {
        use std::fs;
        let directory = std::env::temp_dir().join(format!(
            "messenger-download-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&directory).unwrap();
        let original = directory.join("załącznik.tar.gz");
        let mut active = Vec::new();
        assert!(
            available_destination(&original, &active)
                .unwrap()
                .ends_with("załącznik.tar.gz")
        );
        fs::write(&original, "first file").unwrap();
        active.push(
            crate::platform::normal_path(&directory.canonicalize().unwrap())
                .join("ZAŁĄCZNIK.TAR (1).GZ"),
        );
        assert!(
            available_destination(&original, &active)
                .unwrap()
                .ends_with("załącznik.tar (2).gz")
        );
        assert_eq!(fs::read_to_string(&original).unwrap(), "first file");
        fs::remove_dir_all(directory).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn reservations_share_names_and_release_on_all_early_returns() {
        let directory =
            std::env::temp_dir().join(format!("messenger-reservation-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let active = ActiveDownloads::default();
        let first = Reservation::new(&directory.join("Zażółć.txt"), &active).unwrap();
        let second = Reservation::new(&directory.join("ZAŻÓŁĆ.TXT"), &active.clone()).unwrap();
        assert!(!crate::platform::same_path(&first.path, &second.path));
        assert_eq!(active.borrow().len(), 2);
        drop(first);
        drop(second);
        assert!(active.borrow().is_empty());
        for name in [
            "CON.txt",
            "nul",
            "COM1.txt",
            "LPT¹.txt",
            "name.",
            "name ",
            "name:stream",
        ] {
            assert!(
                Reservation::new(&directory.join(name), &active).is_err(),
                "{name}"
            );
        }
        assert!(active.borrow().is_empty());
        std::fs::remove_dir(directory).unwrap();
    }
}

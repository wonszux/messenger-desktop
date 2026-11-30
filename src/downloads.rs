use crate::errors;

#[cfg(windows)]
pub(crate) fn available_destination(
    suggested: &std::path::Path,
    active: &std::collections::HashSet<std::path::PathBuf>,
) -> std::io::Result<std::path::PathBuf> {
    use std::{ffi::OsString, io};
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
        if !active.contains(&candidate) && !candidate.try_exists()? {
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
    if let Some(script) = blob_script(url)
        && webview.evaluate_script(&script).is_err()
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
        use std::{collections::HashSet, fs};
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
        let mut active = HashSet::new();
        assert_eq!(available_destination(&original, &active).unwrap(), original);
        fs::write(&original, "first file").unwrap();
        active.insert(directory.join("załącznik.tar (1).gz"));
        assert_eq!(
            available_destination(&original, &active).unwrap(),
            directory.join("załącznik.tar (2).gz")
        );
        assert_eq!(fs::read_to_string(&original).unwrap(), "first file");
        fs::remove_dir_all(directory).unwrap();
    }
}

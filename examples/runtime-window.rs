//! Windows benchmark helper, never linked into the application. Tao's visible
//! thread-event HWND can fool Process.MainWindowHandle; never close that HWND.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            UI::WindowsAndMessaging::*,
        },
        core::BOOL,
    };
    struct Search {
        pid: u32,
        windows: Vec<HWND>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: EnumWindows runs synchronously. LPARAM points to the unique
        // live Search below. Getter buffers/PID remain valid through each call.
        unsafe {
            let search = &mut *(data.0 as *mut Search);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            // Visibility can change during minimize/restore; it is not window
            // identity. The class/title/PID match remains valid while hidden.
            if pid == search.pid {
                let mut class = [0; 128];
                let mut title = [0; 128];
                let cn = GetClassNameW(hwnd, &mut class) as usize;
                let tn = GetWindowTextW(hwnd, &mut title) as usize;
                // Native Tao uses Window Class; the historical Tauri baseline
                // overrides it. Both have a static title. Never match the
                // thread event target or the differently titled managed popups.
                if matches!(
                    String::from_utf16_lossy(&class[..cn]).as_str(),
                    "Window Class" | "Tauri Window"
                ) && String::from_utf16_lossy(&title[..tn]) == "Messenger"
                {
                    search.windows.push(hwnd);
                }
            }
            BOOL(1)
        }
    }
    let mut args = std::env::args().skip(1);
    let pid: u32 = args.next().ok_or("Expected owned test PID")?.parse()?;
    let action = args.next().ok_or("Expected wait/minimize/restore/close")?;
    if !matches!(action.as_str(), "wait" | "minimize" | "restore" | "close") {
        return Err("Unsupported benchmark action".into());
    }
    let start = Instant::now();
    let hwnd = loop {
        let mut search = Search {
            pid,
            windows: Vec::new(),
        };
        // SAFETY: callback has exclusive access to Search for this enumeration.
        unsafe {
            EnumWindows(Some(visit), LPARAM((&mut search as *mut Search) as isize))?;
        }
        match search.windows.as_slice() {
            [hwnd] => break *hwnd,
            [] if action == "wait" && start.elapsed() < Duration::from_secs(30) => {
                thread::sleep(Duration::from_millis(20));
            }
            _ => return Err("No unique Messenger main window for the owned test process".into()),
        }
    };
    // SAFETY: the unique matching HWND belongs to the supplied test PID. The
    // caller retains/checks its original process identity throughout the run.
    unsafe {
        match action.as_str() {
            "close" => PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))?,
            "minimize" | "restore" => {
                let minimized = action == "minimize";
                ShowWindowAsync(hwnd, if minimized { SW_MINIMIZE } else { SW_RESTORE }).ok()?;
                let deadline = Instant::now() + Duration::from_secs(3);
                while IsIconic(hwnd).as_bool() != minimized {
                    if Instant::now() >= deadline {
                        return Err("Window state transition timed out".into());
                    }
                    thread::sleep(Duration::from_millis(20));
                }
            }
            _ => {}
        }
        println!(
            "{}",
            serde_json::json!({"window": hwnd.0 as usize, "minimized": IsIconic(hwnd).as_bool()})
        );
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {
    eprintln!("The runtime window probe requires Windows.");
    std::process::exit(2);
}

//! Account-free Windows integration probe. Uses the production WebView factory.
//! Requires a new, empty MESSENGER_DATA_DIR. No credentials or conversation data.
#![allow(dead_code)] // The production modules also expose the normal app entry paths.

#[cfg(windows)]
#[path = "../src/downloads.rs"]
mod downloads;
#[cfg(windows)]
#[path = "../src/errors.rs"]
mod errors;
#[cfg(windows)]
#[path = "../src/navigation.rs"]
mod navigation;
#[cfg(windows)]
#[path = "../src/paths.rs"]
mod paths;
#[cfg(windows)]
#[path = "../src/platform/mod.rs"]
mod platform;
#[cfg(windows)]
#[path = "../src/webview.rs"]
mod webview;
#[cfg(windows)]
#[path = "../src/window.rs"]
mod window;

#[cfg(windows)]
mod app {
    use std::{cell::RefCell, collections::HashMap, rc::Rc};
    use tao::window::WindowId;
    #[derive(Clone, Debug)]
    pub enum UserEvent {
        Blob(WindowId, String),
        RendererFailed(WindowId),
        Close(WindowId),
        Result(String),
        Tick,
    }
    pub type Views = Rc<RefCell<HashMap<WindowId, Rc<crate::webview::View>>>>;
}

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use app::{UserEvent, Views};
    use std::{
        cell::{Cell, RefCell},
        collections::HashMap,
        rc::Rc,
        time::{Duration, Instant},
    };
    use tao::{
        event::Event,
        event_loop::{ControlFlow, EventLoopBuilder},
    };
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS,
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
        COREWEBVIEW2_PERMISSION_STATE_ALLOW, ICoreWebView2_3, ICoreWebView2_13,
    };
    use webview2_com::{DownloadStartingEventHandler, PermissionRequestedEventHandler, take_pwstr};
    use windows_core::{HSTRING, Interface};
    use wry::WebViewExtWindows;

    let root = std::env::var_os("MESSENGER_DATA_DIR")
        .ok_or("Set MESSENGER_DATA_DIR to a new empty directory")?;
    let root = std::path::PathBuf::from(root);
    if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_some()
        || std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_some()
    {
        return Err(
            "Unset WebView2 data-folder/browser-argument overrides before this isolated probe"
                .into(),
        );
    }
    if root.exists() {
        return Err("Probe requires a directory that does not exist yet".into());
    }
    platform::prepare()?;
    let paths = paths::Paths::acquire()?;
    errors::init(&paths.root);
    let download_dir = root.join("probe-downloads");
    std::fs::create_dir(&download_dir)?;
    let fixture_dir = root.join("probe-fixture");
    std::fs::create_dir(&fixture_dir)?;
    std::fs::write(
        fixture_dir.join("native-probe.html"),
        "<!doctype html><meta charset=utf-8><title>Native integration probe</title><body>Local probe, no account</body>",
    )?;
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let window_target = Rc::new((*event_loop).clone());
    let proxy = event_loop.create_proxy();
    let views: Views = Rc::new(RefCell::new(HashMap::new()));
    let view = webview::create(&window_target, &views, proxy.clone(), &root, None)?;
    println!("Native WebView constructed");
    let main_id = view.window.id();
    let download_ui = Rc::new(Cell::new(true));
    let ui_result = download_ui.clone();
    // SAFETY: UI thread; profile belongs only to this new isolated probe directory.
    unsafe {
        view.webview.webview().add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    let mut kind = Default::default();
                    args.PermissionKind(&mut kind)?;
                    println!("Fixture permission kind: {}", kind.0);
                    if kind == COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS {
                        let mut uri = windows_core::PWSTR::null();
                        args.Uri(&mut uri)?;
                        if url::Url::parse(&take_pwstr(uri)).is_ok_and(|u| {
                            u.origin().ascii_serialization() == "https://www.messenger.com"
                        }) {
                            // Fixture-only equivalent of approving multiple downloads.
                            // The production handler always leaves this to the user.
                            args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)?;
                        }
                    }
                }
                Ok(())
            })),
            &mut 0,
        )?;
        view.webview
            .webview()
            .cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_4>()?
            .add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut handled = windows_core::BOOL::default();
                        args.Handled(&mut handled)?;
                        println!("Fixture download start; handled={}", handled.as_bool());
                        ui_result.set(ui_result.get() && !handled.as_bool());
                    }
                    Ok(())
                })),
                &mut 0,
            )?;
        view.webview
            .webview()
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .SetDefaultDownloadFolderPath(&HSTRING::from(download_dir.as_path()))?;
        // Test-only mapping in a new empty profile. Production code never maps
        // Messenger to local content. It makes the integration probe deterministic.
        view.webview
            .webview()
            .cast::<ICoreWebView2_3>()?
            .SetVirtualHostNameToFolderMapping(
                &HSTRING::from("www.messenger.com"),
                &HSTRING::from(fixture_dir.as_path()),
                COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS,
            )?;
    }
    view.webview
        .load_url("https://www.messenger.com/native-probe.html")?;
    println!("Local fixture navigation requested");
    views.borrow_mut().insert(main_id, Rc::new(view));
    let start = Instant::now();
    let tick_proxy = proxy.clone();
    std::thread::spawn(move || {
        for _ in 0..31 {
            std::thread::sleep(Duration::from_secs(2));
            if tick_proxy.send_event(UserEvent::Tick).is_err() {
                break;
            }
        }
    });
    let mut stage = 0;
    let mut pending = false;

    event_loop.run(move |event, _, flow| {
        let _keep_lock = &paths;
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Close(id)) => { views.borrow_mut().remove(&id); }
            Event::UserEvent(UserEvent::Blob(id, url)) => {
                let view = views.borrow().get(&id).cloned();
                if let Some(view) = view { downloads::start_blob(&view.webview, &url); }
            }
            Event::UserEvent(UserEvent::RendererFailed(_)) => panic!("Probe renderer failed"),
            Event::UserEvent(UserEvent::Result(result)) => {
                pending = false;
                if result == "true" {
                    stage += 1;
                    println!("PASS native stage {stage}");
                } else if stage != 0 { panic!("Native probe assertion failed at stage {stage}"); }
            }
            Event::UserEvent(UserEvent::Tick) => {
                if start.elapsed() > Duration::from_secs(60) { panic!("Native probe timed out at stage {stage}"); }
                if pending { return; }
                let view = views.borrow().get(&main_id).cloned().expect("main probe view");
                let script = match stage {
                    0 => "document.readyState === 'complete' && document.title === 'Native integration probe'",
                    1 => {
                        assert_eq!(views.borrow().len(), 1);
                        "document.body.replaceChildren(); window.__probe = { href: location.href, popup: window.open('about:blank') }; true"
                    }
                    2 => {
                        if views.borrow().len() < 2 { return; }
                        assert_eq!(views.borrow().len(), 2, "managed popup");
                        "__probe.popup !== null && !__probe.popup.closed && (__probe.popup.document.body.textContent = 'probe', true)"
                    }
                    3 => "window.__blob = URL.createObjectURL(new Blob(['native attachment probe'], {type:'text/plain'})); var a=document.createElement('a'); a.href=__blob; a.download='native-smoke-ąę.txt'; document.body.append(a); a.click(); a.remove(); location.href === __probe.href",
                    4 => {
                        if std::fs::read_to_string(download_dir.join("native-smoke-ąę.txt")).ok().as_deref() != Some("native attachment probe") { return; }
                        assert_eq!(std::fs::read_to_string(download_dir.join("native-smoke-ąę.txt")).expect("named blob download"), "native attachment probe");
                        std::fs::write(download_dir.join("native-smoke-ąę.txt"), "preserve the first file").unwrap();
                        "var a=document.createElement('a'); a.href=__blob; a.download='native-smoke-ąę.txt'; document.body.append(a); a.click(); a.remove(); true"
                    }
                    5 => {
                        if std::fs::read_to_string(download_dir.join("native-smoke-ąę (1).txt")).ok().as_deref() != Some("native attachment probe") { return; }
                        assert_eq!(std::fs::read_to_string(download_dir.join("native-smoke-ąę.txt")).unwrap(), "preserve the first file");
                        assert!(std::fs::read_dir(&download_dir).unwrap().filter_map(Result::ok).count() >= 2, "duplicate name kept both files");
                        "var a=document.createElement('a'); a.href=__blob; document.body.append(a); a.click(); a.remove(); window.open(__blob); location.href === __probe.href"
                    }
                    6 => {
                        let files: Vec<_> = std::fs::read_dir(&download_dir).unwrap().filter_map(Result::ok).collect();
                        if files.len() < 4 || files.iter().any(|entry| !std::fs::read_to_string(entry.path()).is_ok_and(|s| s == "native attachment probe" || s == "preserve the first file")) { return; }
                        assert!(std::fs::read_dir(&download_dir).unwrap().filter_map(Result::ok).count() >= 4, "anchor and popup blobs downloaded");
                        view.window.set_minimized(true);
                        "location.href === __probe.href"
                    }
                    7 => { view.window.set_minimized(false); "__probe.popup.close(); true" }
                    8 => {
                        if views.borrow().len() > 1 { return; }
                        assert_eq!(views.borrow().len(), 1, "script-closed popup released");
                        assert!(download_ui.get(), "native download UI remains enabled after Wry's handler");
                        println!("PASS: named/duplicate/blob downloads, opener reference, popup close, minimize/restore requests and unchanged document URL");
                        views.borrow_mut().clear();
                        *flow = ControlFlow::Exit;
                        return;
                    }
                    _ => unreachable!(),
                };
                let response_proxy = proxy.clone();
                pending = true;
                view.webview.evaluate_script_with_callback(script, move |result| { let _ = response_proxy.send_event(UserEvent::Result(result)); }).expect("probe evaluation");
            }
            Event::LoopDestroyed => { views.borrow_mut().clear(); }
            _ => {}
        }
    });
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The native-smoke probe currently requires Windows/WebView2.");
    std::process::exit(2);
}

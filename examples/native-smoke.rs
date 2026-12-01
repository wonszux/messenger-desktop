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
    use std::rc::Rc;
    use tao::window::WindowId;
    #[derive(Clone, Debug)]
    pub enum UserEvent {
        Blob(WindowId, u64, String),
        RendererFailed(WindowId),
        BrowserFailed,
        External(url::Url),
        Close(WindowId),
        Result(String),
        Tick,
    }
    pub type Views = Rc<crate::webview::Registry>;
}

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().any(|arg| arg == "--profile-check") {
        return profile_check();
    }
    use app::{UserEvent, Views};
    use std::{
        cell::Cell,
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
    use windows::core::{HSTRING, Interface};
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
        r#"<!doctype html><meta charset=utf-8><title>Native integration probe</title><body>Local probe, no account</body><script>addEventListener("load", () => setTimeout(() => { window.open("https://example.invalid/unverified"); location.href="mailto:fixture@example.invalid"; }, 0));</script>"#,
    )?;
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let window_target = Rc::new((*event_loop).clone());
    let proxy = event_loop.create_proxy();
    let views: Views = Rc::default();
    let view = Rc::new(webview::create(
        &window_target,
        &views,
        proxy.clone(),
        &root,
        None,
    )?);
    println!("Native WebView constructed");
    let main_id = view.window.id();
    let download_ui = Rc::new(Cell::new(true));
    let ui_result = download_ui.clone();
    let cancellations = Rc::new(Cell::new(0));
    let cancellation_result = cancellations.clone();
    // SAFETY: UI thread; profile belongs only to this new isolated probe directory.
    unsafe {
        view.webview.webview().add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    let mut kind = Default::default();
                    args.PermissionKind(&mut kind)?;
                    println!("Fixture permission kind: {}", kind.0);
                    if kind == COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS {
                        let mut uri = windows::core::PWSTR::null();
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
                        let mut handled = windows::core::BOOL::default();
                        args.Handled(&mut handled)?;
                        println!("Fixture download start; handled={}", handled.as_bool());
                        ui_result.set(ui_result.get() && !handled.as_bool());
                        args.DownloadOperation()?.add_StateChanged(
                            &webview2_com::StateChangedEventHandler::create(Box::new(
                                |operation, _| {
                                    if let Some(operation) = operation {
                                        let mut state = Default::default();
                                        let mut reason = Default::default();
                                        operation.State(&mut state)?;
                                        operation.InterruptReason(&mut reason)?;
                                        println!(
                                            "Fixture download state={} interrupt={}",
                                            state.0, reason.0
                                        );
                                    }
                                    Ok(())
                                },
                            )),
                            &mut 0,
                        )?;
                        let mut path = windows::core::PWSTR::null();
                        args.ResultFilePath(&mut path)?;
                        if std::path::Path::new(&take_pwstr(path))
                            .file_name()
                            .is_some_and(|name| name == "cancel-probe.txt")
                        {
                            args.DownloadOperation()?.Cancel()?;
                            cancellation_result.set(cancellation_result.get() + 1);
                        }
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
    // Serve canonical recovery navigations locally too. The wildcard answers
    // every request on this host, including favicons, without network fallback.
    let recovery_html = std::fs::read(fixture_dir.join("native-probe.html"))?;
    let fail_recovery = Rc::new(Cell::new(false));
    let fail_request = fail_recovery.clone();
    let recovery_navigation_failed = Rc::new(Cell::new(false));
    let failed_navigation = recovery_navigation_failed.clone();
    // SAFETY: UI thread; response streams copy fixture bytes; callback owns no view.
    unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::*;
        let core = view.webview.webview();
        core.AddWebResourceRequestedFilter(
            &HSTRING::from("https://www.facebook.com/*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        )?;
        core.add_WebResourceRequested(
            &webview2_com::WebResourceRequestedEventHandler::create(Box::new(
                move |sender, args| {
                    if let (Some(sender), Some(args)) = (sender, args) {
                        let mut uri = windows::core::PWSTR::null();
                        args.Request()?.Uri(&mut uri)?;
                        let is_document = take_pwstr(uri) == navigation::START_URL;
                        if is_document && fail_request.replace(false) {
                            // Test-only network failure: Chromium rejects this
                            // unsafe loopback port without contacting Meta.
                            args.Request()?
                                .SetUri(windows::core::w!("https://127.0.0.1:1/"))?;
                            return Ok(());
                        }
                        let body = if is_document {
                            recovery_html.as_slice()
                        } else {
                            b""
                        };
                        let stream = windows::Win32::UI::Shell::SHCreateMemStream(Some(body))
                            .ok_or_else(windows::core::Error::from_thread)?;
                        let environment = sender.cast::<ICoreWebView2_2>()?.Environment()?;
                        let response = environment.CreateWebResourceResponse(
                            &stream,
                            if is_document { 200 } else { 204 },
                            windows::core::w!("OK"),
                            windows::core::w!("Content-Type: text/html; charset=utf-8\r\n"),
                        )?;
                        args.SetResponse(&response)?;
                    }
                    Ok(())
                },
            )),
            &mut 0,
        )?;
        core.add_NavigationCompleted(
            &webview2_com::NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut success = windows::core::BOOL::default();
                    args.IsSuccess(&mut success)?;
                    if !success.as_bool() {
                        failed_navigation.set(true);
                    }
                }
                Ok(())
            })),
            &mut 0,
        )?;
    }
    views.borrow_mut().insert(main_id, view.clone());
    view.webview
        .load_url("https://www.messenger.com/native-probe.html")?;
    println!("Local fixture navigation requested");
    drop(view);
    let start = Instant::now();
    let tick_proxy = proxy.clone();
    std::thread::spawn(move || {
        for _ in 0..46 {
            std::thread::sleep(Duration::from_secs(2));
            if tick_proxy.send_event(UserEvent::Tick).is_err() {
                break;
            }
        }
    });
    let mut stage = 0;
    let mut pending = false;
    let mut expect_renderer_failure = false;
    let mut expect_browser_failure = false;
    let mut renderer_failures = 0;

    event_loop.run(move |event, _, flow| {
        let _keep_lock = &paths;
        *flow = if views.closing.get() { ControlFlow::Exit } else { ControlFlow::Wait };
        match event {
            Event::UserEvent(UserEvent::Close(id)) => { views.close(id); }
            Event::UserEvent(UserEvent::Blob(id, document, url)) => { views.blob(id, document, &url); }
            Event::UserEvent(UserEvent::RendererFailed(id)) => {
                assert!(expect_renderer_failure && id == main_id, "unexpected renderer failure");
                expect_renderer_failure = false;
                renderer_failures += 1;
                views.recover(id, main_id).unwrap();
                println!("PASS actual renderer failure dispatched and recovery requested");
            }
            Event::UserEvent(UserEvent::BrowserFailed) => {
                assert!(expect_browser_failure, "unexpected browser failure");
                views.shutdown();
                views.shutdown();
                assert!(views.borrow().is_empty());
                println!("PASS actual browser failure dispatched; shutdown completed");
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::External(url)) => panic!("Unverified external navigation escaped fixture: {}", if url.host_str() == Some("example.invalid") { "timer popup" } else { "unexpected destination" }),
            Event::UserEvent(UserEvent::Result(result)) => {
                pending = false;
                if result == "true" {
                    stage += 1;
                    println!("PASS native stage {stage}");
                } else if !matches!(stage, 0 | 13 | 15) { panic!("Native probe assertion failed at stage {stage}"); }
            }
            Event::UserEvent(UserEvent::Tick) => {
                if start.elapsed() > Duration::from_secs(90) { panic!("Native probe timed out at stage {stage}"); }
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
                    7 => {
                        view.window.set_minimized(false);
                        "for (const d of [document, __probe.popup.document]) { const a=d.createElement('a'); a.href=__blob; a.download='concurrent-ąę.txt'; d.body.append(a); a.click(); a.remove(); } true"
                    }
                    8 => {
                        if !["concurrent-ąę.txt", "concurrent-ąę (1).txt"].iter().all(|name| std::fs::read_to_string(download_dir.join(name)).ok().as_deref() == Some("native attachment probe")) { return; }
                        "__probe.popup.close(); __probe.popup.close(); true"
                    }
                    9 => {
                        if views.borrow().len() > 1 { return; }
                        assert_eq!(views.borrow().len(), 1, "script-closed popup released");
                        assert!(download_ui.get(), "native download UI remains enabled after Wry's handler");
                        "window.__windows = Array.from({length:5}, () => window.open('about:blank')); true"
                    }
                    10 => {
                        if views.borrow().len() < 5 { return; }
                        assert_eq!(views.borrow().len(), 5, "four popup limit");
                        let popup_id = *views.borrow().keys().find(|id| **id != main_id).unwrap();
                        views.recover(popup_id, main_id).unwrap();
                        views.close(popup_id);
                        views.recover(popup_id, main_id).unwrap();
                        assert_eq!(views.borrow().len(), 4, "failed popup closed idempotently; main retained");
                        "__windows.forEach(w => { if(w && !w.closed) { w.close(); w.close(); } }); location.href === __probe.href"
                    }
                    11 => {
                        if views.borrow().len() > 1 { return; }
                        assert!(!views.blob(main_id, view.document.get().wrapping_sub(1), "blob:https://www.messenger.com/stale"));
                        "var b=URL.createObjectURL(new Blob(['cancel fixture'], {type:'text/plain'})); var a=document.createElement('a'); a.href=b; a.download='cancel-probe.txt'; document.body.append(a); a.click(); a.remove(); true"
                    }
                    12 | 14 => {
                        assert_eq!(views.borrow().len(), 1);
                        assert_eq!(cancellations.get(), 1, "native download cancellation requested");
                        assert!(views.downloads.borrow().is_empty(), "terminal/cancelled downloads released reservations");
                        if stage == 12 { fail_recovery.set(true); }
                        expect_renderer_failure = true;
                        // SAFETY: UI thread; destructive DevTools fault injection
                        // targets only this probe's dedicated, account-free profile.
                        unsafe { view.webview.webview().CallDevToolsProtocolMethod(
                            windows::core::w!("Page.crash"), windows::core::w!("{}"),
                            &webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))),
                        ).expect("renderer fault injection"); }
                        stage += 1;
                        return;
                    }
                    13 => {
                        if !recovery_navigation_failed.get() { return; }
                        assert_eq!(renderer_failures, 1);
                        println!("PASS recovery navigation failed; next renderer failure must still dispatch");
                        stage += 1;
                        return;
                    }
                    15 => "document.readyState === 'complete' && document.title === 'Native integration probe' && location.pathname === '/messages/'",
                    16 => {
                        assert_eq!(renderer_failures, 2, "both actual renderer failures consumed one recovery each");
                        assert!(views.recover(main_id, main_id).is_err(), "third recovery is refused");
                        println!("PASS: downloads from two windows, UI flag, popup limit/idempotent close, stale blob rejection and bounded recovery");
                        expect_browser_failure = true;
                        // SAFETY: same isolated test environment; never a system
                        // browser, shared user profile or application watchdog.
                        unsafe { view.webview.webview().CallDevToolsProtocolMethod(
                            windows::core::w!("Browser.crash"), windows::core::w!("{}"),
                            &webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))),
                        ).expect("browser fault injection"); }
                        stage += 1;
                        return;
                    }
                    17 => return,
                    _ => unreachable!(),
                };
                let response_proxy = proxy.clone();
                pending = true;
                view.webview.evaluate_script_with_callback(script, move |result| { let _ = response_proxy.send_event(UserEvent::Result(result)); }).expect("probe evaluation");
            }
            Event::LoopDestroyed => { views.shutdown(); }
            _ => {}
        }
    });
}

/// Blank production WebView owner for the isolated old/new concurrency matrix.
/// No navigation, fixture mapping, account or browser data inspection.
#[cfg(windows)]
fn profile_check() -> Result<(), Box<dyn std::error::Error>> {
    use std::rc::Rc;
    use tao::{
        event::{Event, WindowEvent},
        event_loop::{ControlFlow, EventLoopBuilder},
    };
    if std::env::var_os("MESSENGER_DATA_DIR").is_none() {
        return Err("Profile check requires an explicit isolated MESSENGER_DATA_DIR".into());
    }
    platform::prepare()?;
    let paths = paths::Paths::acquire()?;
    if !platform::runtime_supported() {
        return Err("WebView2 114+ is required".into());
    }
    let event_loop = EventLoopBuilder::<app::UserEvent>::with_user_event().build();
    let target = Rc::new((*event_loop).clone());
    let views: app::Views = Rc::default();
    let view = webview::create(
        &target,
        &views,
        event_loop.create_proxy(),
        &paths.root,
        None,
    )?;
    views.borrow_mut().insert(view.window.id(), Rc::new(view));
    println!("PROFILE_READY");
    event_loop.run(move |event, _, flow| {
        let _keep_lock = &paths;
        *flow = ControlFlow::Wait;
        if matches!(
            event,
            Event::WindowEvent {
                event: WindowEvent::CloseRequested | WindowEvent::Destroyed,
                ..
            }
        ) {
            views.shutdown();
            *flow = ControlFlow::Exit;
        }
        if matches!(event, Event::LoopDestroyed) {
            views.shutdown();
        }
    });
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The native-smoke probe currently requires Windows/WebView2.");
    std::process::exit(2);
}

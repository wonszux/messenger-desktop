use crate::{app::UserEvent, errors, paths::APP_ID};
use std::{
    io,
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
use tao::{event_loop::EventLoopProxy, window::WindowId};
use webview2_com::LaunchingExternalUriSchemeEventHandler;
use webview2_com::{
    DownloadStartingEventHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, ProcessFailedEventHandler, WindowCloseRequestedEventHandler,
};
use webview2_com::{NavigationStartingEventHandler, NewWindowRequestedEventHandler};
use webview2_com::{StateChangedEventHandler, take_pwstr};
use windows::core::Interface;
use windows::{
    Win32::{
        Globalization::{CSTR_EQUAL, CompareStringOrdinal},
        System::Com::CoTaskMemFree,
        UI::{
            Shell::{
                FOLDERID_LocalAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
                SetCurrentProcessExplicitAppUserModelID, ShellExecuteW,
            },
            WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW, SW_SHOWNORMAL},
        },
    },
    core::{BOOL, PCWSTR, w},
};
use wry::{WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

pub(crate) fn runtime_supported() -> bool {
    wry::webview_version().is_ok_and(|version| supported_version(&version))
}

fn supported_version(version: &str) -> bool {
    version
        .split('.')
        .next()
        .and_then(|n| n.parse::<u32>().ok())
        .is_some_and(|major| major >= 114)
}

pub(crate) fn same_path(left: &std::path::Path, right: &std::path::Path) -> bool {
    let left: Vec<u16> = left.as_os_str().encode_wide().collect();
    let right: Vec<u16> = right.as_os_str().encode_wide().collect();
    // SAFETY: slices supply valid UTF-16 buffers and explicit lengths; the OS
    // performs ordinal case folding without locale-dependent Unicode rules.
    unsafe { CompareStringOrdinal(&left, &right, true) == CSTR_EQUAL }
}

pub(crate) fn normal_path(path: &std::path::Path) -> PathBuf {
    use std::path::{Component, Prefix};
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return path.to_owned();
    };
    let mut result = match prefix.kind() {
        Prefix::VerbatimDisk(drive) => PathBuf::from(format!("{}:\\", char::from(drive))),
        Prefix::VerbatimUNC(server, share) => {
            let mut prefix = std::ffi::OsString::from(r"\\");
            prefix.push(server);
            prefix.push(r"\");
            prefix.push(share);
            PathBuf::from(prefix)
        }
        _ => return path.to_owned(),
    };
    result.extend(parts.filter(|part| !matches!(part, Component::RootDir)));
    result
}

fn external_allowed(url: &url::Url, source: &str, gesture: bool) -> bool {
    gesture
        && matches!(url.scheme(), "http" | "https")
        && crate::navigation::destination(url) == crate::navigation::Destination::External
        && url::Url::parse(source).is_ok_and(|source| {
            crate::navigation::destination(&source) == crate::navigation::Destination::Internal
        })
}

pub(crate) fn prepare() -> Result<(), &'static str> {
    // SAFETY: NUL-terminated static ID; called once on the main thread.
    unsafe { SetCurrentProcessExplicitAppUserModelID(w!("com.fabia.messenger-desktop")) }
        .map_err(|_| "Could not set the Windows application identity.")?;
    Ok(())
}

pub(crate) fn data_root() -> io::Result<PathBuf> {
    // SAFETY: known-folder API returns a terminated COM allocation. Copy it
    // before freeing exactly once with the matching allocator.
    unsafe {
        let value = SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None)
            .map_err(io::Error::other)?;
        let path = value.to_string().map_err(io::Error::other);
        CoTaskMemFree(Some(value.0.cast()));
        Ok(PathBuf::from(path?).join(APP_ID))
    }
}

pub(crate) fn open_external(url: &url::Url) -> io::Result<()> {
    if crate::navigation::destination(url) != crate::navigation::Destination::External {
        return Err(io::Error::other("Blocked system dispatch"));
    }
    let target: Vec<u16> = url.as_str().encode_utf16().chain(Some(0)).collect();
    // SAFETY: terminated URL remains alive through the call; no shell command,
    // executable parameters, or custom protocol can cross this boundary.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(target.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        Err(io::Error::other("System opener failed"))
    } else {
        Ok(())
    }
}

pub(crate) fn configure<'a>(
    builder: WebViewBuilder<'a>,
    popup: Option<wry::NewWindowFeatures>,
    root: &std::path::Path,
) -> Result<WebViewBuilder<'a>, &'static str> {
    // Some("") replaces Wry's defaults, including its SmartScreen-disable flag.
    let builder = builder.with_additional_browser_args("");
    let environment = if let Some(features) = popup {
        features.opener.environment
    } else {
        create_environment(root)?
    };
    Ok(builder.with_environment(environment))
}

fn create_environment(root: &std::path::Path) -> Result<ICoreWebView2Environment, &'static str> {
    use webview2_com::{
        CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler,
        wait_with_pump,
    };
    let options = CoreWebView2EnvironmentOptions::default();
    let path: Vec<u16> = root.as_os_str().encode_wide().chain(Some(0)).collect();
    let (sender, receiver) = std::sync::mpsc::channel();
    // SAFETY: Tao initialized COM when creating the window on this UI thread.
    // Configure options before COM ownership, without concurrent UnsafeCell access.
    // Strings live through the API invocation. Wait with a message pump, not recv.
    unsafe {
        options.set_exclusive_user_data_folder_access(true);
        options.set_additional_browser_arguments(String::new());
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(), PCWSTR(path.as_ptr()), &ICoreWebView2EnvironmentOptions::from(options),
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |status, environment| {
                let result = status.and_then(|_| environment.ok_or_else(|| windows::core::Error::from_hresult(windows::core::HRESULT(0x80004003_u32 as i32))));
                let _ = sender.send(result);
                Ok(())
            })),
        ).map_err(|_| "Could not create an exclusive WebView2 environment. Close all other Messenger instances.")?;
    }
    let environment = wait_with_pump(receiver).map_err(|_| "WebView2 environment initialization was interrupted.")?
        .map_err(|_| "Could not open the WebView2 profile exclusively. Close the old version and retry; no profile files were moved.")?;
    // Verify the selected environment too: policy/runtime-folder overrides must
    // not bypass the direct-EXE API minimum.
    // SAFETY: UI thread; consume the getter's allocation exactly once.
    let version = unsafe {
        let mut version = windows::core::PWSTR::null();
        environment
            .BrowserVersionString(&mut version)
            .map_err(|_| "Could not verify the selected WebView2 version.")?;
        take_pwstr(version)
    };
    if !supported_version(&version) {
        return Err(
            "Messenger requires WebView2 Runtime 114 or newer. Update Evergreen WebView2 and restart.",
        );
    }
    // Environment and registry overrides can silently replace the requested
    // directory. Refuse before creating a controller if our lock would protect
    // a different profile. Do not edit the user's environment or policies.
    // SAFETY: UI thread COM object, getter allocation consumed by take_pwstr.
    let actual = unsafe {
        let mut path = windows::core::PWSTR::null();
        environment
            .cast::<ICoreWebView2Environment7>()
            .and_then(|env| env.UserDataFolder(&mut path))
            .map_err(|_| "Could not verify the actual WebView2 data directory.")?;
        PathBuf::from(take_pwstr(path))
    };
    let actual = actual
        .canonicalize()
        .map_err(|_| "Could not resolve the actual WebView2 profile.")?;
    let expected = root
        .canonicalize()
        .map_err(|_| "Could not resolve the locked profile.")?;
    if !same_path(&actual, &expected) {
        return Err(
            "WebView2 selected a different data directory through an environment variable or system policy. Startup stopped because that profile is not locked. Align the test directory overrides or contact your administrator.",
        );
    }
    Ok(environment)
}

pub(crate) fn popup_response(view: &wry::WebView) -> wry::NewWindowResponse {
    wry::NewWindowResponse::Create {
        webview: view.webview(),
    }
}

pub(crate) fn attach(
    view: &wry::WebView,
    proxy: EventLoopProxy<UserEvent>,
    id: WindowId,
    active: crate::downloads::ActiveDownloads,
    recovery: std::rc::Rc<crate::webview::Recovery>,
    document: std::rc::Rc<std::cell::Cell<u64>>,
) -> windows::core::Result<()> {
    attach_close(view, proxy.clone(), id)?;
    let core = view.webview();
    // SAFETY: called immediately after construction on the COM/UI thread. Core
    // owns callbacks until close; they capture only proxies and IDs, not core.
    unsafe {
        core.Settings()?.SetIsWebMessageEnabled(false)?;
        let mut token = 0;
        let nav_proxy = proxy.clone();
        core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else {
                    return Ok(());
                };
                let mut raw = windows::core::PWSTR::null();
                args.Uri(&mut raw)?;
                let url = url::Url::parse(&take_pwstr(raw)).ok();
                let mut gesture = BOOL::default();
                args.IsUserInitiated(&mut gesture)?;
                let mut redirected = BOOL::default();
                args.IsRedirected(&mut redirected)?;
                let mut source = windows::core::PWSTR::null();
                // Source is the current top-level document, NOT the initiating
                // frame. NavigationStarting exposes no equivalent of popup
                // OriginalSourceFrameInfo. This is a scope check, not frame
                // provenance or proof of a physical click (host APIs also set
                // IsUserInitiated). Do not carry activation across redirects.
                sender.Source(&mut source)?;
                let source = take_pwstr(source);
                if let Some(url) = url.filter(|url| {
                    external_allowed(url, &source, gesture.as_bool() && !redirected.as_bool())
                }) {
                    let _ = nav_proxy.send_event(UserEvent::External(url));
                }
                Ok(())
            })),
            &mut token,
        )?;
        let popup_proxy = proxy.clone();
        core.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut raw = windows::core::PWSTR::null();
                args.Uri(&mut raw)?;
                let raw = take_pwstr(raw);
                let Ok(url) = url::Url::parse(&raw) else {
                    return Ok(());
                };
                let mut gesture = BOOL::default();
                args.IsUserInitiated(&mut gesture)?;
                // Wry retains its own deferral. Read frame metadata here, before
                // its deferred callback discards it. Missing metadata fails closed.
                let source = args
                    .cast::<ICoreWebView2NewWindowRequestedEventArgs3>()
                    .and_then(|args| args.OriginalSourceFrameInfo())
                    .and_then(|frame| {
                        let mut raw = windows::core::PWSTR::null();
                        frame.Source(&mut raw)?;
                        Ok(take_pwstr(raw))
                    });
                if let Ok(source) = source {
                    if external_allowed(&url, &source, gesture.as_bool()) {
                        let _ = popup_proxy.send_event(UserEvent::External(url));
                    } else if crate::navigation::destination(&url)
                        == crate::navigation::Destination::Blob
                        && url::Url::parse(&source).is_ok_and(|source| {
                            source.origin()
                                == url::Url::parse(url.path())
                                    .map(|u| u.origin())
                                    .unwrap_or(url::Origin::new_opaque())
                        })
                    {
                        let _ = popup_proxy.send_event(UserEvent::Blob(id, document.get(), raw));
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        // Deny all OS protocols from every frame. Shared policy also blocks
        // mailto/tel; browser gesture metadata alone does not grant system IPC.
        core.cast::<ICoreWebView2_18>()?
            .add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        args.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        // Wry's attributes default to Some(accept), so even an application that
        // specifies no handler gets Handled=true. Run AFTER Wry, preserving the
        // destination and cancellation while restoring the native download UI.
        core.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()); };
                let result = (|| {
                    let mut cancelled = BOOL::default();
                    args.Cancel(&mut cancelled)?;
                    if cancelled.as_bool() { return Ok(()); }
                    let operation = args.DownloadOperation()?;
                    let mut suggested = windows::core::PWSTR::null();
                    args.ResultFilePath(&mut suggested)?;
                    let suggested = PathBuf::from(take_pwstr(suggested));
                    let reservation = crate::downloads::Reservation::new(&suggested, &active)
                        .map_err(|_| windows::core::Error::from_hresult(windows::core::HRESULT(0x80004005_u32 as i32)))?;
                    args.SetResultFilePath(&windows::core::HSTRING::from(reservation.path.as_path()))?;
                    let lease = std::rc::Rc::new(std::cell::RefCell::new(Some(reservation)));
                    let callback_lease = lease.clone();
                    let registration = std::rc::Rc::new(std::cell::Cell::new(0));
                    let callback_registration = registration.clone();
                    let mut state_token = 0;
                    operation.add_StateChanged(&StateChangedEventHandler::create(Box::new(move |operation, _| {
                        if let Some(operation) = operation {
                            let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                            operation.State(&mut state)?;
                            let mut resumable = BOOL::default();
                            if state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                                operation.CanResume(&mut resumable)?;
                            }
                            // Interrupted downloads can resume into the same path.
                            // Keep their reservation and callback until terminal.
                            if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED
                                || state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED && !resumable.as_bool() {
                                let released = callback_lease.borrow_mut().take();
                                drop(released);
                                operation.remove_StateChanged(callback_registration.get())?;
                            }
                        }
                        Ok(())
                    })), &mut state_token)?;
                    registration.set(state_token);
                    if let Err(error) = args.SetHandled(false) {
                        // Cancel first; the callback/lease survives conservatively
                        // if unregistering fails. No path is reused while active.
                        let _ = args.SetCancel(true);
                        let _ = operation.remove_StateChanged(state_token);
                        return Err(error);
                    }
                    Ok(())
                })();
                if result.is_err() {
                    args.SetCancel(true)?;
                    errors::report("Could not safely start the attachment download. Check the download directory and retry.");
                }
                result
            })),
            &mut token,
        )?;
        let process_recovery = recovery.clone();
        core.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                args.ProcessFailedKind(&mut kind)?;
                if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                    if process_recovery.failed() { let _ = proxy.send_event(UserEvent::RendererFailed(id)); }
                } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                    let _ = proxy.send_event(UserEvent::BrowserFailed);
                } else { errors::report("A WebView process failed. If Messenger stops responding, close and reopen it."); }
            }
            Ok(())
        })), &mut token)?;
        core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut success = BOOL::default();
                    args.IsSuccess(&mut success)?;
                    if !success.as_bool() {
                        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                        args.WebErrorStatus(&mut status)?;
                        if status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                            errors::record(
                                "Document navigation failed. Check the network and retry.",
                            );
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}

pub(crate) fn attach_close(
    view: &wry::WebView,
    proxy: EventLoopProxy<UserEvent>,
    id: WindowId,
) -> windows::core::Result<()> {
    // SAFETY: UI thread; callback holds no reference back to the WebView.
    unsafe {
        view.webview().add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                let _ = proxy.send_event(UserEvent::Close(id));
                Ok(())
            })),
            &mut 0,
        )?;
    }
    Ok(())
}

pub(crate) fn fatal(message: &str) {
    let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    // SAFETY: terminated strings remain valid until the modal dialog returns.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            w!("Messenger"),
            MB_OK | MB_ICONWARNING,
        );
    }
}

pub(crate) fn warning(message: &'static str) {
    static VISIBLE: AtomicBool = AtomicBool::new(false);
    if VISIBLE.swap(true, Ordering::Relaxed) {
        return;
    }
    if std::thread::Builder::new()
        .name("error-dialog".into())
        .spawn(move || {
            fatal(message);
            VISIBLE.store(false, Ordering::Relaxed);
        })
        .is_err()
    {
        VISIBLE.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_dispatch_requires_native_activation_and_scoped_source() {
        let url = url::Url::parse("https://example.test/").unwrap();
        assert!(external_allowed(&url, crate::navigation::START_URL, true));
        assert!(!external_allowed(&url, crate::navigation::START_URL, false));
        for source in [
            "about:blank",
            "https://evil.test/",
            "https://www.facebook.com/",
            "https://www.facebook.com/messages-evil",
        ] {
            assert!(!external_allowed(&url, source, true));
        }
        for target in [
            "mailto:fixture@example.test",
            "tel:123",
            "file:///C:/test.exe",
            crate::navigation::START_URL,
        ] {
            assert!(!external_allowed(
                &url::Url::parse(target).unwrap(),
                crate::navigation::START_URL,
                true
            ));
        }
    }

    #[test]
    fn runtime_minimum_and_download_path_forms() {
        for version in ["114.0.0.0", "158.0.4370.45", "158.0.1.0 dev"] {
            assert!(supported_version(version));
        }
        for version in ["", "broken", "113.99.99.99"] {
            assert!(!supported_version(version));
        }
        assert_eq!(
            normal_path(std::path::Path::new(r"\\?\C:\downloads\file.txt")),
            PathBuf::from(r"C:\downloads\file.txt")
        );
        assert_eq!(
            normal_path(std::path::Path::new(r"\\?\UNC\server\share\file.txt")),
            PathBuf::from(r"\\server\share\file.txt")
        );
    }
}

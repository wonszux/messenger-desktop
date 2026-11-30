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
use webview2_com::{StateChangedEventHandler, take_pwstr};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        System::{
            Com::CoTaskMemFree,
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
        },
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
use windows_core::Interface;
use wry::{WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

pub(crate) fn prepare() -> Result<(), &'static str> {
    // SAFETY: NUL-terminated static ID; called once on the main thread.
    unsafe { SetCurrentProcessExplicitAppUserModelID(w!("com.fabia.messenger-desktop")) }
        .map_err(|_| "Could not set the Windows application identity.")?;
    if std::env::var_os("MESSENGER_DATA_DIR").is_none()
        && legacy_running().map_err(|_| "Could not check for the previous Messenger process.")?
    {
        return Err(
            "Close the previous Messenger Desktop application before starting this version.",
        );
    }
    Ok(())
}

fn legacy_running() -> windows_core::Result<bool> {
    // SAFETY: snapshot handle is closed on every path after creation. Entry size
    // matches the struct, and executable names are read only up to their NUL.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|c| *c == 0)
                    .unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..end])
                    .eq_ignore_ascii_case("messenger-desktop-tauri.exe")
                {
                    found = true;
                    break;
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        CloseHandle(snapshot)?;
        Ok(found)
    }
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
    _: EventLoopProxy<UserEvent>,
    _: WindowId,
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
                let result = status.and_then(|_| environment.ok_or_else(|| windows_core::Error::from_hresult(windows_core::HRESULT(0x80004003_u32 as i32))));
                let _ = sender.send(result);
                Ok(())
            })),
        ).map_err(|_| "Could not create an exclusive WebView2 environment. Close all other Messenger instances.")?;
    }
    wait_with_pump(receiver).map_err(|_| "WebView2 environment initialization was interrupted.")?
        .map_err(|_| "Could not open the WebView2 profile exclusively. Close the old version and retry; no profile files were moved.")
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
) -> windows_core::Result<()> {
    attach_close(view, proxy.clone(), id)?;
    let core = view.webview();
    // SAFETY: called immediately after construction on the COM/UI thread. Core
    // owns callbacks until close; they capture only proxies and IDs, not core.
    unsafe {
        core.Settings()?.SetIsWebMessageEnabled(false)?;
        let mut token = 0;
        // Deny OS-protocol dispatch from subframes too. Main-document mailto/tel
        // links are explicitly dispatched by the shared URL policy.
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
        let active = std::rc::Rc::new(std::cell::RefCell::new(std::collections::HashSet::new()));
        core.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut cancelled = BOOL::default();
                    args.Cancel(&mut cancelled)?;
                    if cancelled.as_bool() { return Ok(()); }
                    let mut suggested = windows_core::PWSTR::null();
                    args.ResultFilePath(&mut suggested)?;
                    let suggested = std::path::PathBuf::from(take_pwstr(suggested));
                    let destination = match crate::downloads::available_destination(&suggested, &active.borrow()) {
                        Ok(path) => path,
                        Err(_) => {
                            args.SetCancel(true)?;
                            errors::report("Could not choose a safe attachment filename. Check the download directory.");
                            return Ok(());
                        }
                    };
                    args.SetResultFilePath(&windows_core::HSTRING::from(destination.as_path()))?;
                    active.borrow_mut().insert(destination.clone());
                    let weak_active = std::rc::Rc::downgrade(&active);
                    let registration = std::rc::Rc::new(std::cell::Cell::new(0));
                    let callback_registration = registration.clone();
                    let mut state_token = 0;
                    let callback_destination = destination.clone();
                    let state_result = args.DownloadOperation()?.add_StateChanged(&StateChangedEventHandler::create(Box::new(move |operation, _| {
                        if let Some(operation) = operation {
                            let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                            operation.State(&mut state)?;
                            if state != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                                if let Some(active) = weak_active.upgrade() { active.borrow_mut().remove(&callback_destination); }
                                operation.remove_StateChanged(callback_registration.get())?;
                            }
                        }
                        Ok(())
                    })), &mut state_token);
                    if let Err(error) = state_result {
                        active.borrow_mut().remove(&destination);
                        args.SetCancel(true)?;
                        return Err(error);
                    }
                    registration.set(state_token);
                    args.SetHandled(false)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        core.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                args.ProcessFailedKind(&mut kind)?;
                if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                    let _ = proxy.send_event(UserEvent::RendererFailed(id));
                } else { errors::report("A WebView process failed. If Messenger stops responding, close and reopen it."); }
            }
            Ok(())
        })), &mut token)?;
        core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(|_, args| {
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
) -> windows_core::Result<()> {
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

use crate::{app::UserEvent, errors, paths::APP_ID};
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSAlert, NSApplication, NSMenu, NSMenuItem, NSModalResponseOK, NSSavePanel, NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSProcessInfo, NSString, NSURL};
use std::{io, path::PathBuf};
use tao::{event_loop::EventLoopProxy, window::WindowId};
use wry::{WebViewBuilder, WebViewBuilderExtDarwin, WebViewBuilderExtMacos, WebViewExtMacOS};

pub(crate) fn prepare() -> Result<(), &'static str> {
    if NSProcessInfo::processInfo()
        .operatingSystemVersion()
        .majorVersion
        < 14
    {
        return Err(
            "Messenger Desktop requires macOS 14 or newer for its isolated persistent WebKit store.",
        );
    }
    if std::env::var_os("MESSENGER_DATA_DIR").is_some() {
        return Err(
            "MESSENGER_DATA_DIR only isolates WebView2 on Windows. Use a separate macOS user account for WKWebView benchmarks.",
        );
    }
    Ok(())
}

pub(crate) fn runtime_supported() -> bool {
    wry::webview_version().is_ok()
}

pub(crate) fn data_root() -> io::Result<PathBuf> {
    std::env::var_os("HOME")
        .map(|home| {
            PathBuf::from(home)
                .join("Library/Application Support")
                .join(APP_ID)
        })
        .ok_or_else(|| io::Error::other("Home directory unavailable"))
}

pub(crate) fn open_external(url: &url::Url) -> io::Result<()> {
    if crate::navigation::destination(url) != crate::navigation::Destination::External {
        return Err(io::Error::other("Blocked system dispatch"));
    }
    let url = NSURL::URLWithString(&NSString::from_str(url.as_str()))
        .ok_or_else(|| io::Error::other("Invalid system URL"))?;
    if NSWorkspace::sharedWorkspace().openURL(&url) {
        Ok(())
    } else {
        Err(io::Error::other("System opener failed"))
    }
}

pub(crate) fn configure<'a>(
    builder: WebViewBuilder<'a>,
    popup: Option<wry::NewWindowFeatures>,
    proxy: EventLoopProxy<UserEvent>,
    id: WindowId,
    recovery: std::rc::Rc<crate::webview::Recovery>,
) -> Result<WebViewBuilder<'a>, &'static str> {
    let builder = builder
        // Requires macOS 14 (the deployment target in the app bundle and CI).
        .with_data_store_identifier(*b"MessengerDesktop")
        .with_on_web_content_process_terminate_handler(move || {
            if recovery.failed() {
                let _ = proxy.send_event(UserEvent::RendererFailed(id));
            }
        })
        .with_download_started_handler(|_, destination| {
            let Some(mtm) = MainThreadMarker::new() else {
                return false;
            };
            let panel = NSSavePanel::savePanel(mtm);
            if let Some(name) = destination.file_name().and_then(|s| s.to_str()) {
                panel.setNameFieldStringValue(&NSString::from_str(name));
            }
            panel.setCanCreateDirectories(true);
            if panel.runModal() != NSModalResponseOK {
                return false;
            }
            let Some(path) = panel.URL().and_then(|url| url.path()) else {
                return false;
            };
            *destination = PathBuf::from(path.to_string());
            // WKDownload requires a new destination. Never remove an existing
            // file to satisfy it, even after the save panel's Replace prompt.
            if destination.try_exists().unwrap_or(true) {
                errors::report("Choose a new attachment filename. Existing files are preserved.");
                return false;
            }
            true
        })
        .with_download_completed_handler(|_, _, success| {
            if success {
                errors::record("Attachment download completed.");
            } else {
                errors::report("Attachment download failed or was cancelled. Please try again.");
            }
        });
    Ok(if let Some(features) = popup {
        builder.with_webview_configuration(features.opener.target_configuration)
    } else {
        builder
    })
}

pub(crate) fn popup_response(view: &wry::WebView) -> wry::NewWindowResponse {
    use objc2::rc::Retained;
    wry::NewWindowResponse::Create {
        webview: Retained::into_super(view.webview()),
    }
}

pub(crate) fn install_menu() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let main = NSMenu::new(mtm);
    let application = NSMenu::new(mtm);
    let edit = NSMenu::new(mtm);
    let window = NSMenu::new(mtm);
    for (title, submenu) in [
        ("Messenger", &application),
        ("Edit", &edit),
        ("Window", &window),
    ] {
        let item = NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(title));
        item.setSubmenu(Some(submenu));
        main.addItem(&item);
    }
    for (menu, title, action, key) in [
        (&application, "Quit Messenger", sel!(terminate:), "q"),
        (&window, "Close", sel!(performClose:), "w"),
        (&window, "Minimize", sel!(performMiniaturize:), "m"),
        (&edit, "Undo", sel!(undo:), "z"),
        (&edit, "Cut", sel!(cut:), "x"),
        (&edit, "Copy", sel!(copy:), "c"),
        (&edit, "Paste", sel!(paste:), "v"),
        (&edit, "Select All", sel!(selectAll:), "a"),
    ] {
        // SAFETY: standard AppKit responder-chain selectors, nil target. Menu
        // items are retained by their parent menu, which NSApplication retains.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            )
        };
        menu.addItem(&item);
    }
    NSApplication::sharedApplication(mtm).setMainMenu(Some(&main));
    NSApplication::sharedApplication(mtm).setWindowsMenu(Some(&window));
}

pub(crate) fn fatal(message: &str) {
    if let Some(mtm) = MainThreadMarker::new() {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(message));
        alert.runModal();
    }
}

pub(crate) fn warning(message: &'static str) {
    // Runtime details remain in the bounded log; avoid nested WK callback loops.
    eprintln!("Messenger: {message}");
}

use crate::{
    app::{UserEvent, Views},
    errors,
    navigation::{Destination, destination},
    platform, window,
};
use std::{cell::Cell, path::Path, rc::Rc};
use tao::{
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    window::Window,
};
use wry::{NewWindowFeatures, NewWindowResponse, WebContext, WebView, WebViewBuilder};

pub(crate) struct View {
    // Rust drops fields in declaration order: WebView, window, then context.
    pub webview: WebView,
    pub window: Window,
    pub recoveries: Cell<u8>,
    _context: WebContext,
}

pub(crate) fn create(
    target: &Rc<EventLoopWindowTarget<UserEvent>>,
    views: &Views,
    proxy: EventLoopProxy<UserEvent>,
    root: &Path,
    popup: Option<NewWindowFeatures>,
) -> Result<View, &'static str> {
    let is_popup = popup.is_some();
    let window = window::create(target, is_popup)?;
    let id = window.id();
    let mut context = WebContext::new(Some(root.to_owned()));
    let nav_proxy = proxy.clone();
    let popup_proxy = proxy.clone();
    let popup_target = Rc::downgrade(target);
    let weak_views = Rc::downgrade(views);
    let popup_root = root.to_owned();
    let mut builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_devtools(cfg!(debug_assertions))
        // WKWebView otherwise grants media capture by default in Wry 0.58.2.
        .with_permission_handler(|_| wry::PermissionResponse::Default)
        .with_initialization_script(include_str!("links.js"))
        .with_navigation_handler(move |raw| {
            if is_popup && raw == "about:blank" {
                return true;
            }
            let Ok(url) = url::Url::parse(&raw) else {
                return false;
            };
            match destination(&url) {
                Destination::Internal => true,
                Destination::Blob => {
                    let _ = nav_proxy.send_event(UserEvent::Blob(id, raw));
                    false
                }
                Destination::External => {
                    if platform::open_external(&url).is_err() {
                        errors::report("Could not open the link in its system application.");
                    }
                    false
                }
                Destination::Blocked => false,
            }
        })
        .with_new_window_req_handler(move |raw, features| {
            // A blank managed popup supports window.open('', ...), then navigation.
            // The browser continues to enforce opener origin access.
            let route = url::Url::parse(&raw).ok().map(|u| destination(&u));
            match route {
                Some(Destination::Blob) => {
                    let _ = popup_proxy.send_event(UserEvent::Blob(id, raw));
                }
                Some(Destination::External) => {
                    if let Ok(url) = url::Url::parse(&raw)
                        && platform::open_external(&url).is_err()
                    {
                        errors::report("Could not open the link in its system application.");
                    }
                }
                _ if raw == "about:blank" || route == Some(Destination::Internal) => {
                    let Some(popup_target) = popup_target.upgrade() else {
                        return NewWindowResponse::Deny;
                    };
                    let Some(views) = weak_views.upgrade() else {
                        return NewWindowResponse::Deny;
                    };
                    if views.borrow().len() >= 5 {
                        errors::record("Popup limit reached.");
                        return NewWindowResponse::Deny;
                    }
                    match create(
                        &popup_target,
                        &views,
                        popup_proxy.clone(),
                        &popup_root,
                        Some(features),
                    ) {
                        Ok(view) => {
                            let response = platform::popup_response(&view.webview);
                            views.borrow_mut().insert(view.window.id(), Rc::new(view));
                            return response;
                        }
                        Err(message) => errors::report(message),
                    }
                }
                _ => {}
            }
            NewWindowResponse::Deny
        });
    if !is_popup {
        builder = builder.with_url("https://www.messenger.com/");
    }
    let builder = platform::configure(builder, popup, proxy.clone(), id, root)?;
    let webview = builder.build(&window).map_err(|_| "Could not initialize the system WebView. Check the runtime, data directory and that the previous Messenger version is closed.")?;
    #[cfg(windows)]
    platform::attach(&webview, proxy, id)
        .map_err(|_| "Could not attach the native WebView lifecycle handlers.")?;
    Ok(View {
        webview,
        window,
        recoveries: Cell::new(0),
        _context: context,
    })
}

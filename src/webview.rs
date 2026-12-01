use crate::{
    app::{UserEvent, Views},
    errors,
    navigation::{Destination, destination},
    platform, window,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::Path,
    rc::Rc,
};
use tao::{
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    window::Window,
};
use wry::{NewWindowFeatures, NewWindowResponse, WebView, WebViewBuilder};

#[derive(Default)]
pub(crate) struct Registry {
    views: RefCell<HashMap<tao::window::WindowId, Rc<View>>>,
    pub closing: Cell<bool>,
    creating: Cell<usize>,
    #[cfg(windows)]
    pub downloads: crate::downloads::ActiveDownloads,
}

impl Registry {
    pub fn borrow(&self) -> std::cell::Ref<'_, HashMap<tao::window::WindowId, Rc<View>>> {
        self.views.borrow()
    }
    pub fn borrow_mut(&self) -> std::cell::RefMut<'_, HashMap<tao::window::WindowId, Rc<View>>> {
        self.views.borrow_mut()
    }
    pub fn close(&self, id: tao::window::WindowId) {
        let removed = self.views.borrow_mut().remove(&id);
        drop(removed);
    }
    pub fn shutdown(&self) {
        self.closing.set(true);
        let removed = std::mem::take(&mut *self.views.borrow_mut());
        drop(removed);
    }
    pub fn blob(&self, id: tao::window::WindowId, document: u64, url: &str) -> bool {
        let view = self.views.borrow().get(&id).cloned();
        let Some(view) = view.filter(|view| view.document.get() == document && !self.closing.get())
        else {
            return false;
        };
        crate::downloads::start_blob(&view.webview, url);
        true
    }
    pub fn recover(
        &self,
        id: tao::window::WindowId,
        main_id: tao::window::WindowId,
    ) -> Result<(), &'static str> {
        if self.closing.get() {
            return Ok(());
        }
        let view = self.views.borrow().get(&id).cloned();
        let Some(view) = view else {
            return Ok(());
        };
        if id != main_id {
            self.close(id);
            return Ok(());
        }
        if !view.recovery.retry() {
            return Err("Messenger has repeatedly failed. Close and reopen the application.");
        }
        errors::record("Web content process failed; requesting a bounded reload.");
        view.webview
            .load_url(crate::navigation::START_URL)
            .map_err(|_| "Could not recover Messenger. Close and reopen the application.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_failure_events_are_coalesced_until_the_request_is_consumed() {
        let recovery = Recovery::default();
        assert!(recovery.failed());
        for _ in 0..10 {
            assert!(!recovery.failed());
        }
        assert!(recovery.retry());
        // No NavigationCompleted is needed: the reload may fail offline,
        // be cancelled, or never finish before another renderer exits.
        assert!(recovery.failed());
        assert!(!recovery.failed());
        assert!(recovery.retry());
        assert!(recovery.failed());
        assert!(!recovery.retry());
    }

    #[test]
    fn recovery_budget_is_not_reset_by_navigation_or_repeated_failures() {
        let recovery = Recovery::default();
        for _ in 0..2 {
            assert!(recovery.failed());
            assert!(recovery.retry());
        }
        for _ in 0..10 {
            assert!(recovery.failed());
            assert!(!recovery.retry());
        }
    }
}

#[derive(Default)]
pub(crate) struct Recovery {
    attempts: Cell<u8>,
    // A queued failure event, not an in-flight navigation. Waiting for page
    // success here would suppress future crashes after offline/failed reloads.
    pending: Cell<bool>,
}

impl Recovery {
    pub fn failed(&self) -> bool {
        !self.pending.replace(true)
    }
    pub fn retry(&self) -> bool {
        // Consume before load_url, which can pump native callbacks. A fresh
        // process failure during that navigation must be queued independently.
        self.pending.set(false);
        if self.attempts.get() >= 2 {
            return false;
        }
        self.attempts.set(self.attempts.get() + 1);
        true
    }
}

pub(crate) struct View {
    // Rust drops fields in declaration order: WebView, then window.
    pub webview: WebView,
    pub window: Window,
    pub recovery: Rc<Recovery>,
    pub document: Rc<Cell<u64>>,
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
    let document = Rc::new(Cell::new(0_u64));
    #[cfg(target_os = "macos")]
    let popup_document = document.clone();
    let nav_document = document.clone();
    let view_document = document.clone();
    let recovery = Rc::new(Recovery::default());
    let nav_proxy = proxy.clone();
    let popup_proxy = proxy.clone();
    let popup_target = Rc::downgrade(target);
    let weak_views = Rc::downgrade(views);
    let popup_root = root.to_owned();
    // Explicit WebView2 environment / WKWebView configuration owns the store.
    // Neither backend retains the optional WebContext (GTK-only context state).
    let builder = WebViewBuilder::new()
        .with_devtools(cfg!(debug_assertions))
        // WKWebView otherwise grants media capture by default in Wry 0.58.2.
        .with_permission_handler(|_| wry::PermissionResponse::Default)
        .with_initialization_script(include_str!("links.js"))
        .with_navigation_handler(move |raw| {
            if is_popup && raw == "about:blank" {
                nav_document.set(nav_document.get().wrapping_add(1));
                return true;
            }
            let Ok(url) = url::Url::parse(&raw) else {
                return false;
            };
            match destination(&url) {
                Destination::Internal => {
                    nav_document.set(nav_document.get().wrapping_add(1));
                    true
                }
                Destination::Blob => {
                    let _ = nav_proxy.send_event(UserEvent::Blob(id, nav_document.get(), raw));
                    false
                }
                Destination::External => {
                    // Windows dispatch uses native gesture metadata after build.
                    // macOS fails closed until Wry exposes navigationAction.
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
                    #[cfg(not(windows))]
                    let _ = popup_proxy.send_event(UserEvent::Blob(id, popup_document.get(), raw));
                }
                Some(Destination::External) => {
                    // Wry defers this callback and discards IsUserInitiated.
                    // Native Windows NewWindowRequested handles external URLs.
                }
                _ if raw == "about:blank" || route == Some(Destination::Internal) => {
                    let Some(popup_target) = popup_target.upgrade() else {
                        return NewWindowResponse::Deny;
                    };
                    let Some(views) = weak_views.upgrade() else {
                        return NewWindowResponse::Deny;
                    };
                    if views.closing.get() || !views.borrow().contains_key(&id) {
                        return NewWindowResponse::Deny;
                    }
                    if views.borrow().len() + views.creating.get() >= 5 {
                        errors::record("Popup limit reached.");
                        return NewWindowResponse::Deny;
                    }
                    views.creating.set(views.creating.get() + 1);
                    let created = create(
                        &popup_target,
                        &views,
                        popup_proxy.clone(),
                        &popup_root,
                        Some(features),
                    );
                    views.creating.set(views.creating.get() - 1);
                    // Native construction pumps messages; opener may have closed.
                    if views.closing.get() || !views.borrow().contains_key(&id) {
                        drop(created);
                        return NewWindowResponse::Deny;
                    }
                    match created {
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
    #[cfg(windows)]
    let builder = platform::configure(builder, popup, root)?;
    #[cfg(target_os = "macos")]
    let builder = platform::configure(builder, popup, proxy.clone(), id, recovery.clone())?;
    let webview = builder.build(&window).map_err(|_| "Could not initialize the system WebView. Check the runtime, data directory and that the previous Messenger version is closed.")?;
    #[cfg(windows)]
    platform::attach(
        &webview,
        proxy,
        id,
        views.downloads.clone(),
        recovery.clone(),
        document,
    )
    .map_err(|_| "Could not attach the native WebView lifecycle handlers.")?;
    Ok(View {
        webview,
        window,
        recovery,
        document: view_document,
    })
}

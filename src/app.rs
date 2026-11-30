use crate::{
    downloads, errors,
    paths::Paths,
    platform,
    webview::{self, View},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowId,
};

#[derive(Clone, Debug)]
pub(crate) enum UserEvent {
    Blob(WindowId, String),
    RendererFailed(WindowId),
    // Wry does not expose WKUIDelegate webViewDidClose on macOS.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Close(WindowId),
}

pub(crate) type Views = Rc<RefCell<HashMap<WindowId, Rc<View>>>>;

pub(crate) fn run() -> Result<(), &'static str> {
    platform::prepare()?;
    let paths = Paths::acquire().map_err(|_| "Could not lock the application data directory. Close all Messenger instances and check directory permissions.")?;
    errors::init(&paths.root);
    if wry::webview_version().is_err() {
        return Err(
            "The system WebView runtime is unavailable. On Windows, install Microsoft Edge WebView2 Runtime from microsoft.com and restart Messenger.",
        );
    }
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    // Keep this owner in run's outer scope. WebView callbacks hold only Weak
    // references: a cloned Tao target itself retains the event-loop runner.
    let window_target = Rc::new((*event_loop).clone());
    #[cfg(target_os = "macos")]
    platform::install_menu();
    let views: Views = Rc::new(RefCell::new(HashMap::new()));
    let view = webview::create(
        &window_target,
        &views,
        event_loop.create_proxy(),
        &paths.root,
        None,
    )?;
    let main_id = view.window.id();
    views.borrow_mut().insert(main_id, Rc::new(view));
    event_loop.run(move |event, _, control_flow| {
        let _keep_profile_lock = &paths;
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested | WindowEvent::Destroyed,
                ..
            }
            | Event::UserEvent(UserEvent::Close(window_id)) => {
                if window_id == main_id {
                    views.borrow_mut().clear();
                    *control_flow = ControlFlow::Exit;
                } else {
                    views.borrow_mut().remove(&window_id);
                }
            }
            Event::UserEvent(UserEvent::Blob(id, url)) => {
                let view = views.borrow().get(&id).cloned();
                if let Some(view) = view {
                    downloads::start_blob(&view.webview, &url);
                }
            }
            Event::UserEvent(UserEvent::RendererFailed(id)) => {
                let view = views.borrow().get(&id).cloned();
                if let Some(view) = view {
                    // Bound retries for each window; never restart indefinitely.
                    if view.recoveries.get() < 2 {
                        view.recoveries.set(view.recoveries.get() + 1);
                        errors::record("Web content process failed; requesting a bounded reload.");
                        if view.webview.load_url("https://www.messenger.com/").is_err() {
                            errors::report(
                                "Could not recover Messenger. Close and reopen the application.",
                            );
                        }
                    } else {
                        errors::report(
                            "Messenger has repeatedly failed. Close and reopen the application.",
                        );
                    }
                }
            }
            Event::LoopDestroyed => {
                views.borrow_mut().clear();
            }
            _ => {}
        }
    });
}

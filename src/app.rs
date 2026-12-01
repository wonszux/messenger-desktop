use crate::{errors, paths::Paths, platform, webview};
use std::rc::Rc;
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowId,
};

#[derive(Clone, Debug)]
pub(crate) enum UserEvent {
    Blob(WindowId, u64, String),
    RendererFailed(WindowId),
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    BrowserFailed,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    External(url::Url),
    // Wry does not expose WKUIDelegate webViewDidClose on macOS.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Close(WindowId),
}

pub(crate) type Views = Rc<webview::Registry>;

pub(crate) fn run() -> Result<(), &'static str> {
    platform::prepare()?;
    let paths = Paths::acquire().map_err(|_| "Could not lock the application data directory. Close all Messenger instances and check directory permissions.")?;
    errors::init(&paths.root);
    if !platform::runtime_supported() {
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
    let views: Views = Rc::default();
    let view = webview::create(
        &window_target,
        &views,
        event_loop.create_proxy(),
        &paths.root,
        None,
    )?;
    let main_id = view.window.id();
    let view = Rc::new(view);
    views.borrow_mut().insert(main_id, view.clone());
    view.webview
        .load_url(crate::navigation::START_URL)
        .map_err(|_| "Could not open Messenger.")?;
    drop(view);
    event_loop.run(move |event, _, control_flow| {
        let _keep_profile_lock = &paths;
        *control_flow = if views.closing.get() {
            ControlFlow::Exit
        } else {
            ControlFlow::Wait
        };
        match event {
            Event::UserEvent(UserEvent::External(url)) => {
                if !views.closing.get() && platform::open_external(&url).is_err() {
                    errors::report("Could not open the link in the system browser.");
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested | WindowEvent::Destroyed,
                ..
            }
            | Event::UserEvent(UserEvent::Close(window_id)) => {
                if window_id == main_id {
                    views.shutdown();
                    *control_flow = ControlFlow::Exit;
                } else {
                    views.close(window_id);
                }
            }
            Event::UserEvent(UserEvent::Blob(id, document, url)) => {
                views.blob(id, document, &url);
            }
            Event::UserEvent(UserEvent::RendererFailed(id)) => {
                if let Err(message) = views.recover(id, main_id) {
                    errors::record(message);
                    views.shutdown();
                    platform::fatal(message);
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(UserEvent::BrowserFailed) => {
                if !views.closing.get() {
                    views.shutdown();
                    let message = "The browser process stopped. Reopen Messenger to continue.";
                    errors::record(message);
                    platform::fatal(message);
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::LoopDestroyed => {
                views.shutdown();
            }
            _ => {}
        }
    });
}

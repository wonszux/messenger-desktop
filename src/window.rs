use crate::app::UserEvent;
use tao::{
    dpi::LogicalSize,
    event_loop::EventLoopWindowTarget,
    window::{Window, WindowBuilder},
};

pub(crate) fn create(
    target: &EventLoopWindowTarget<UserEvent>,
    popup: bool,
) -> Result<Window, &'static str> {
    let builder = WindowBuilder::new()
        .with_title(if popup {
            "Messenger — Sign in"
        } else {
            "Messenger"
        })
        .with_inner_size(LogicalSize::new(if popup { 800.0 } else { 1280.0 }, 800.0))
        .with_min_inner_size(LogicalSize::new(600.0, 500.0));
    #[cfg(windows)]
    let builder = {
        use tao::{platform::windows::IconExtWindows, window::Icon};
        builder.with_window_icon(Icon::from_resource(1, None).ok())
    };
    builder
        .build(target)
        .map_err(|_| "Could not create the Messenger window.")
}

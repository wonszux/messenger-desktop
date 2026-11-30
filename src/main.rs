#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
compile_error!("This application currently supports Windows and macOS only.");

mod app;
mod downloads;
mod errors;
mod navigation;
mod paths;
mod platform;
mod webview;
mod window;

fn main() {
    std::panic::set_hook(Box::new(|_| {
        errors::record("Unexpected native application failure.")
    }));
    if let Err(error) = app::run() {
        // Never log third-party errors verbatim: some contain URLs or local paths.
        errors::record(error);
        platform::fatal(error);
        std::process::exit(1);
    }
}

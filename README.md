# Messenger Desktop

A minimal Rust executable hosting the official [Messenger](https://www.messenger.com/)
website in the operating system WebView. Tao owns the window/event loop; Wry owns
WebView2 on Windows and WKWebView on macOS. No local frontend, application backend,
Tauri, bundled browser, native IPC, Node or Bun build requirement.

This migration is **under review, not production qualified**. Windows native
fixture checks pass; live Messenger account scenarios and native macOS builds/
device checks remain release gates. See [verification](docs/verification.md).

## Build

Install stable Rust (1.92 minimum), Microsoft C++ build tools/Windows SDK,
and the [Evergreen WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/).
From the repository root:

```sh
cargo run
cargo build --release --locked
cargo test --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
```

The executable is `target/release/messenger-desktop.exe`. Optional JavaScript
regression tests use Node 24+: `node --test tests/*.test.mjs`. No npm install is
needed. See [distribution](docs/distribution.md) for NSIS and unsigned macOS apps.

## Behavior and data

- HTTPS Messenger conversations and scoped Facebook login/messaging routes stay
  inside the app. Other HTTP(S) links open in the default browser. `mailto:` and
  `tel:` use their registered applications; arbitrary OS protocols are blocked.
- Native popup handlers preserve internal/blank popup references and their
  shared session. At most four auxiliary windows are allowed.
- Blob attachments stay in their originating WebView. Existing `download`
  metadata is preserved. Windows uses WebView2's download panel for progress,
  cancellation, errors and user-selected **Open file**; files are never launched
  automatically. See [attachment handling](docs/attachment-handling.md).
- Windows reuses `%LOCALAPPDATA%\com.fabia.messenger-desktop` as the **WebView2
  user-data root**, retaining its `EBWebView` subtree. No site data is copied,
  exported or manually edited. Close the old version before starting the new one.
- New log entries rotate at 256 KiB in `<data root>/logs/errors.log`, retaining
  one previous log. A historical oversized log may remain as that previous file
  until the next rotation. Messages contain no conversation
  content, URLs, credentials or encryption material.

macOS code targets version 14+, Apple Silicon and Intel. Its named persistent
WKWebView store, AppKit menus, save panel and media permission prompts require
real Mac validation. macOS download progress/in-flight cancellation and scripted
popup closure remain incomplete; macOS is not advertised as fully supported.

Architecture and dependency decisions are described in [architecture](docs/architecture.md).
Measurements and their limits are in [benchmarks](docs/benchmarks.md); the complete
review report is in [migration report](docs/migration-report.md).

## License

MIT, as declared by the original project.

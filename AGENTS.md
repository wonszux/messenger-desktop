# Messenger Desktop

Minimal Rust/Tao/Wry wrapper for the official Messenger website. Every dependency
and abstraction must earn its place. Windows is primary; macOS requires real
device validation. Linux is outside the current scope.

- Cargo builds the executable. No frontend, Tauri, async runtime, or application
  framework without a concrete requirement and documented tradeoff.
- Keep URL policy and other shared logic independent of platform APIs. Put OS
  integrations and target dependencies behind Windows/macOS cfgs.
- Use idiomatic Rust, fmt, Clippy, explicit errors, and small modules. Document
  every unsafe block with its safety argument. Avoid panics in user paths.
- Keep WebViews, native windows, contexts, and callbacks on the UI thread. Use
  Tao events, bounded recovery and weak ownership. Never poll while idle.
- Treat remote JavaScript as untrusted. No native IPC, command execution,
  custom protocol dispatch, TLS bypass, UA spoofing, or secret/URL logging.
- Inject JavaScript only for demonstrated browser integration gaps. Preserve
  download metadata, native window.open semantics, and page handlers. Maintain
  DOM tests and validate native behavior when changing the script.
- Reuse the existing Windows profile root without moving, editing or exporting
  its contents. Never run old and new builds against the same profile together.
- Do not disable sandboxing, GPU, cache, SmartScreen, or process isolation.
  Optimize from repeatable measurements, distinguishing wrapper and WebView.
- Run cargo test --locked, cargo fmt --all -- --check, cargo clippy --locked
  --all-targets -- -D warnings, and node --test tests/*.test.mjs.
- Record manual/account/macOS checks honestly. Compilation is not feature
  verification. See docs/verification.md for the release gate.
- Installer updates/uninstall preserve user data. No checked-in binaries,
  automatic release publication, signing secrets, or merges to main.
- Keep the Windows CRT linkage explicit; inspect release imports before packaging
  so a clean per-user install does not acquire an undeclared VC++ prerequisite.

# Messenger Desktop

Minimal Rust + Tao 0.38.0 + Wry 0.58.2 wrapper for the official
[Facebook messages](https://www.facebook.com/messages/) website. Windows uses
Evergreen WebView2; macOS 14+ uses WKWebView. No bundled browser, local server,
frontend build, native IPC, Tauri or async runtime.

This branch is for review. Real account/session/history/notification/call tests
and macOS device checks remain release blockers. Successful compilation is not
feature verification; see [verification](docs/verification.md).

## Build and checks

Use Rust 1.92+, Windows C++ Build Tools/SDK and current Evergreen WebView2
(API minimum: 114). The per-user EXE statically links the Windows CRT.

```sh
cargo build --release --locked
cargo test --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
node --test tests/*.test.mjs
```

Node is needed only for DOM tests. The EXE is
`target/release/messenger-desktop.exe`. Build the installer with standard NSIS 3:

```powershell
./scripts/package-windows.ps1 -Makensis 'C:/Program Files (x86)/NSIS/makensis.exe'
```

The script verifies Microsoft's signed Evergreen bootstrapper and writes the
installer/checksums under `dist`. Install/update/uninstall preserve profile data.
No automatic updater or release publication is configured. On a real Mac with
Xcode tools: `sh scripts/package-macos.sh` creates an unsigned native `.app`;
signing, notarization and device validation are separate release gates.

## Behavior and data

Only scoped messaging/authentication routes stay inside the app. Windows opens
external HTTP(S) links using native activation metadata and source scope checks.
Top-level navigation lacks initiating-frame metadata, and browser activation is
not proof of physical input; see the architecture notes. OS schemes, including mailto/tel, are
blocked. macOS external dispatch is blocked pending a suitable native gesture
adapter. The original `window.open`, opener references and download metadata
remain intact. There are at most four managed popup windows.

Windows downloads use WebView2's panel for progress, cancel/resume and explicit
Open file. Existing files are preserved by filename selection; this is not an
atomic guarantee against other processes. No custom downloader exists.

The app keeps the identity `com.fabia.messenger-desktop` and the Windows data root
`%LOCALAPPDATA%\com.fabia.messenger-desktop` (including `EBWebView`). It never
moves, exports or edits site records. Close the old version before opening a
profile with the new one. Changing the start origin does not establish session
continuity. Diagnostics contain fixed messages, with one rotated 256 KiB log.

See [architecture](docs/architecture.md) for ownership, security, profile and
platform limits, [verification](docs/verification.md) for test procedures and
release gates, and [benchmarks](docs/benchmarks.md) for retained measurements.

## License

MIT.

# Native migration review report

Status: implemented for review; **not production release approval**. Work is on
refactor/native-wry-tao, based on 26ff3be5f8fcc9aed0db7ae9bec9f3ae79047d47.
No push, release, merge, history rewrite, user-account login or user-profile
content migration was performed. Original working tree was clean.

## 1. Changes

Replaced Tauri with a root Cargo executable using Wry 0.58.2 and Tao 0.38.0.
Moved the URL policy and attachment logic out of Tauri, replaced opener dispatch
with ShellExecuteW/NSWorkspace, kept native download UI, implemented managed
shared-session popups, removed the window.open override, added exclusive profile
access, bounded logs, renderer reload limits and static Windows CRT linkage to
remove a hidden runtime prerequisite. Added NSIS source, app resources,
Mac packaging preparation, CI, regression probes and measurement scripts.

## 2. Architecture before/after

Documented workflow before: Node/Bun → Tauri CLI/build/bundler → Tauri framework →
Wry/Tao → WebView2, plus Tauri-generated library formats. Cargo alone could also
compile the original Rust manifest. After: Cargo → one Rust executable → Tao
windows/event loop and Wry → system WebView2/WKWebView. Shared policy has no
platform types. Windows/macOS integrations stay in platform modules. There is
no backend, IPC, local frontend, async runtime, service or bundled browser.
See architecture.md for ownership, source audit and security details.

## 3–4. Dependencies

Removed Tauri, tauri-build, tauri-plugin-opener, windows-sys and Tauri CLI. Their
framework runtime/build/codegen/plugin graph and Tokio are absent from Cargo.lock.
Added direct Wry/Tao, url, Windows bindings and embed-resource; macOS adds matching
objc2/AppKit/Foundation bindings. serde_json is retained solely for safe blob URL
escaping. Each dependency, version and feature rationale is listed in
architecture.md. Windows direct dependencies increase 7→8, while all reachable
Windows dependency package IDs decrease 250→102 (including build dependencies).

## 5. Benchmarks

The before/after table, profile experiments, raw data and limitations are in
benchmarks.md and measurements.json. Executable/dependency size reductions are
measured. The installer intentionally embeds the official signed WebView2
bootstrapper and is larger than the historical installer. Installed footprint,
Messenger readiness, equivalent-session private memory/CPU, long sessions and
calls were not comparably measured. No predicted RAM/CPU savings are reported.
The original s/full-LTO release profile is retained pending runtime evidence.

| Measured item | Baseline | Final native build |
|---|---:|---:|
| Executable bytes | 3,089,408 | 940,544 |
| Installer bytes (historical/new) | 1,140,544 | 2,176,334 |
| Reachable Windows dependency packages | 250 | 102 |
| Direct Windows build/runtime dependencies | 7 | 8 |
| Clean build median, three runs | 172.381 s | 52.701 s |
| Title-edit release rebuild median, three runs | 86.038 s | 10.786 s |

The final native EXE statically links the CRT; the baseline does not. Installer
sizes have different bootstrapper inclusion policies. Ranges, raw samples,
hardware context and unmeasured runtime metrics are in benchmarks.md and
measurements.json. These results do not establish lower Messenger RAM/CPU usage.

## 6. Tests

Baseline 4 Rust/16 JS checks passed. Candidate Windows unit tests, all 16 retained
DOM scenarios, fmt and Clippy pass. The native fixture probe passed actual
WebView2 named/duplicate/blob downloads, opener reference/document access, popup
closure and download-UI flag restoration. It also requested minimize/restore and
checked the main document remained intact. The UI automation helper was
unavailable; progress panel appearance, file opening and live Messenger UI were
not visually verified. See verification.md for precise scope and remaining tests.

## 7. Windows

Compilation, release executable startup on an isolated profile, local native
fixture and NSIS compilation have been exercised. Implemented: system opener,
document/popup policy, native downloads, original profile root, app identity,
exclusive WebView2 environment, OS-protocol cancellation, crash callbacks,
bounded reloads and safe diagnostics. Account-based behavior and installer
execution remain unverified. No user's existing session was opened in tests.

## 8. macOS

Prepared: both Apple architectures, macOS 14+ version guard, persistent named
WKWebView store, shared-configuration popups, AppKit menus/Command shortcuts,
native opener/save panel, content-process exit callback, ICNS/Info.plist and
unsigned .app packaging. Windows-hosted Apple-target type checks and Clippy use
the upstream documentation build bypass for Objective-C; native CI and device
testing remain pending. In-flight download progress/cancel UI and scripted
popup closure are not complete. Signing/notarization is not configured.

## 9. User data

The observed Tauri WebView2 root was LocalAppData/com.fabia.messenger-desktop,
containing EBWebView. Native Windows passes the identical root and unnamed
profile, rather than accidentally nesting another EBWebView. No browser records
are moved, deleted, exported or manually edited. File locking and exclusive
WebView2 access prevent competing owners. Continuity of real cookies, IndexedDB
and encrypted history still needs a controlled restart/rollback test.
macOS uses a separate named WebKit store; no Windows/old Mac profile portability
is claimed. See data-lifecycle.md.

## 10–11. Risks and manual work

Messenger authentication endpoints and WebView support can change. Run the
account checklist for login/2FA/checkpoints, history, chat navigation, modifier
links, HTTP and real binary attachments, uploads, clipboard, camera/mic and
voice/video calls. Test disk/network failures, download cancellation and crash
recovery. Native popup references remove the original null-returning workaround
but live OAuth/postMessage flows are not proven by a blank-popup fixture.
Windows now uses normal browser autoplay policy rather than Wry's unconditional
no-user-gesture override; specifically test incoming-call audio after cold launch.
The full OS/account/installer checklist is in verification.md.

## 12. Build/install

Use cargo run/build/test/fmt/clippy from README. Run
scripts/package-windows.ps1 with standard NSIS installed for a per-user installer;
its output is under dist. On a real Mac run sh scripts/package-macos.sh, then
perform the still-required signing/notarization work before distribution.
CI uploads unsigned Windows/Mac artifacts only. GitHub Releases publication is
an explicit later decision, never an automatic workflow step.

## 13. Further optimization

Complete equivalent-session process-tree benchmarks first. The web engine and
Messenger's code dominate the workload and cannot be inferred from wrapper size.
Consider MemoryUsageTargetLevel=Low on minimize only after delivery/call tests,
and compare restore behavior. Keep the event-driven idle loop and browser cache/
GPU/security defaults. Revisit opt-level/LTO from measured build size/time plus
runtime evidence; do not adopt UPX, random Chromium flags or TrySuspend.

## 14. Production blockers

Windows account/session/history/call checks; visual attachment progress/cancel/
Open file and failure cases; installer clean install/upgrade/uninstall/runtime
bootstrap testing in a disposable user/VM; equivalent-session runtime benchmarks
and crash/shutdown tests. Mac release separately requires native CI/device checks,
complete download/popup UX, media entitlement validation, signing and notarization.
The implementation is a reviewable migration, not proof of full Messenger or
macOS feature support. Size results alone do not establish migration success.

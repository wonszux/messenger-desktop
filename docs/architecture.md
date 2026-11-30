# Native architecture and source audit

## Baseline

Commit `26ff3be5f8fcc9aed0db7ae9bec9f3ae79047d47`, initially clean `main`.
Migration branch: `refactor/native-wry-tao`. The audit covered all tracked code,
configuration, both lockfiles, icons, attachment documentation and tests. No
AGENTS.md, CI workflow or standalone installer source existed. A generated NSIS
script and old release artifacts were also inspected. The documented workflow
used Bun/Node and Tauri CLI, although Cargo alone could already compile the Rust
manifest. It generated a Tauri library in three formats and an exe,
and used Tauri Bundler for a current-user NSIS installer. It loaded a remote URL;
there was no frontend to migrate. Baseline tests: 4 Rust and 16 JavaScript passed.

Before: Node/Tauri CLI → tauri-build/codegen/bundler → Tauri runtime → Wry/Tao →
WebView2. URL parsing used Tauri's URL re-export, external links used the opener
plugin's Rust API, and injected JS rerouted modified clicks and replaced
window.open with a function returning null. Downloads restored WebView2 UI in an
extra native handler. Errors were unbounded and included arbitrary error text.

After: Cargo → one Rust executable → Tao event loop/window + Wry WebView → system
WebView2 or WKWebView. Native adapters cover only missing/unsafe defaults and OS
integration. No IPC handler or custom protocols are registered. `serde_json` only
escapes a validated blob URL for JavaScript evaluation.

## Ownership and events

`app.rs` owns the event loop, profile lock and view registry. Each `View` drops
its WebView before its Tao window and WebContext. Popup handlers use weak
registry and window-target references; the registry owns the views. The target's
strong owner stays outside the event-handler closure, preventing a cycle through
Tao's event-loop runner (which owns that closure).
Windows popups share the opener's WebView2 environment. macOS popups share the
WKWebView configuration supplied by WebKit. NewWindowResponse::Create preserves
the browser's opener relationship. Blank popups are permitted in this managed
context; subsequent navigations use the normal policy. A fifth auxiliary popup
is denied. Wry's unrestricted NewWindowResponse::Allow is never used.

Blob fallback, popup close and renderer-failure callbacks send EventLoopProxy
events. Registry borrows are released before evaluating scripts or navigating;
callbacks never own the WebView that retains them. The normal event loop uses
ControlFlow::Wait, with no repeating timers, polling or background service.
One bounded diagnostic-dialog thread may exist on Windows. The separate native
probe uses a bounded tick thread exclusively for test orchestration.

Renderer exits request at most two reloads per window lifetime. Other WebView2
process failures report an error and require reopening if unusable. A browser
process crash is not represented as a successful renderer recovery. macOS uses
Wry's content-process-termination callback. Recovery is implemented but has not
been fault-injection tested against real Messenger calls.

## Versions and dependency decisions

The audit compared baseline Wry 0.55.1/Tao 0.35.2 against stable Wry 0.58.2 and
Tao 0.38.0 from crates.io. The latter pair is also the pairing used by Wry's own
examples, and supports supplying a controlled native popup instance with the
opener environment/configuration. It requires Rust 1.92 and shares
raw-window-handle 0.6.2 through Tao's rwh_06 feature. No direct handle dependency
is needed. Versions are pinned for the native callback/source audit.

| Direct dependency | Purpose |
|---|---|
| wry 0.58.2 | System WebView and document/popup callbacks |
| tao 0.38.0 | Native windows and event loop |
| url 2.5.9 (locked) | Standards-based URL parsing without Tauri types |
| serde_json 1 (retained) | Injection-safe string literal encoding for blob fallback |
| webview2-com 0.39.1, windows-core 0.62.2 (Windows) | Same COM ABI/version family as Wry; native lifecycle/download handlers and exclusive environment |
| windows 0.62.2 (Windows) | ShellExecuteW, known folders, app identity, process snapshot, dialogs; reuses Wry's bindings family |
| embed-resource 3.0.12 (Windows build only) | Icon, manifest and version resource without Tauri build tooling |
| objc2 0.6.5 + objc2-app-kit/foundation 0.3.2 (macOS) | Native URL opener, menus, dialogs/save panel; same family already used by Wry/Tao |

Removed direct dependencies: tauri, tauri-build, tauri-plugin-opener, windows-sys
and @tauri-apps/cli. Tauri runtime/codegen/utils/plugin/bundler and Tokio no longer
occur in the resolved application graph. Wry and Tao are independent libraries
maintained by the Tauri project; their repository name does not make them the
Tauri application framework.

Tao disables defaults x11/dbus and enables only rwh_06. Wry disables x11/defaults
and enables os-webview. Linux packages can still appear in the portable lockfile
but are not compiled on Windows/macOS. Tracing, devtools release support,
custom protocols, proxies, serde integrations and mac-proxy are not enabled.
Target-specific direct dependencies stay in Cargo target tables. No manual
Windows types enter navigation/download-script/shared app logic.

## Security and power

Navigation allows HTTPS Messenger hosts (excluding l.messenger.com) and exact
Facebook app hosts with scoped authentication/messaging paths. Credential-bearing
URLs, nonstandard ports, domain lookalikes and encoded path aliases never become
internal. Blobs must have an allowed HTTPS application origin. External dispatch
revalidates Destination::External and uses ShellExecuteW/NSWorkspace, with no
interpolated command line. Windows also cancels native external-protocol launches
from frames; only the main policy can explicitly dispatch mailto/tel. WebKit's
native navigation delegate requires real-device validation of frame cases.

Wry 0.58.2's default browser arguments disable msSmartScreenProtection. The
Windows adapter supplies an empty argument list and creates the environment with
empty arguments, keeping browser protections, cache, GPU, sandbox and TLS
defaults. WebView2 WebMessage transport is disabled and no host objects are added.
Empty arguments also omit Wry's unconditional no-user-gesture autoplay override;
Windows media follows the browser's normal autoplay policy. Incoming-call audio
immediately after a cold launch needs explicit account testing before release.
Release devtools are disabled. Wry's macOS default media callback grants capture;
the shared explicit PermissionResponse::Default forces the native user prompt.
Clipboard reads use browser permission defaults; normal clipboard shortcuts stay
native, with the required Edit menu on macOS.

WebView2 MemoryUsageTargetLevel is available via Wry/ICoreWebView2_19 and can lower
memory while scripts/network continue. It remains at the runtime default here:
message delivery and voice/video calls during minimization have not been tested.
No TrySuspend, background JS timer, WebLock trick, GPU flag or cache disabling is
used. The release profile stays s/full-LTO/one-codegen-unit/abort/strip until
measurements, including runtime behavior, justify a different choice.

Windows x86_64 MSVC additionally selects crt-static in .cargo/config.toml. A PE
import audit found VCRUNTIME140.dll/VCRUNTIME140_1.dll in the initial native build;
those are not guaranteed on a clean Windows installation. The final executable
links the CRT statically and imports only OS DLLs, avoiding an extra machine-wide
redistributable installer. This increases EXE size; deployment correctness takes
priority. CI checks the import table. Rebuild with maintained Rust/MSVC tools when
runtime security updates are released. Other target triples do not use this flag.

## Source references

These are the versioned upstream sources actually inspected, alongside the
downloaded crates in the Cargo registry:

- [Wry defaults and builder API](https://github.com/tauri-apps/wry/blob/wry-v0.58.2/src/lib.rs)
- [Wry WebView2 environment, download and popup implementation](https://github.com/tauri-apps/wry/blob/wry-v0.58.2/src/webview2/mod.rs)
- [Wry WKWebView download implementation](https://github.com/tauri-apps/wry/blob/wry-v0.58.2/src/wkwebview/download.rs)
- [Wry WKWebView permissions and popup delegate](https://github.com/tauri-apps/wry/blob/wry-v0.58.2/src/wkwebview/class/wry_web_view_ui_delegate.rs)
- [Tao 0.38.0 source](https://docs.rs/crate/tao/0.38.0/source/)
- [Tauri's original Windows data-directory selection](https://github.com/tauri-apps/tauri/blob/tauri-v2.11.1/crates/tauri/src/manager/webview.rs)
- [WebView2 memory target API](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2_19)
- [Rust CRT linkage](https://doc.rust-lang.org/reference/linkage.html#static-and-dynamic-c-runtimes)

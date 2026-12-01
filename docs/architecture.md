# Native architecture

Cargo builds one executable. Tao owns the UI thread, windows and waiting event
loop; Wry embeds the system browser. Shared URL policy uses `url`, independent
of platform APIs. `serde_json` escapes validated blob URLs only. Wry/Tao versions
remain pinned; no frontend, IPC, plugin system, downloader or background service
is introduced. Linux is outside scope.

## Construction and ownership

Main view construction is deliberately blank: create the native environment and
WebView, attach permissions/security/lifecycle/download handlers, register the
View, then call `load_url(START_URL)`. `navigation::START_URL` is also used for
bounded recovery. The fixture configures local responses before navigation.

`Registry` owns views; callbacks hold weak registry/window-target references.
Its closing flag rejects new popups during shutdown. Popup admission includes
views currently being constructed. Wry's existing deferred popup callback checks
its opener both before and after native construction (which can pump messages).
Windows shares the opener environment; macOS shares its WKWebView configuration.
The browser retains its native opener/reference semantics.

Removal takes the View out of the collection, ends the RefCell borrow, then drops
it. Whole-app shutdown takes the map before destruction. Duplicate native/window
close notifications are harmless. Wry 0.58.2's WindowCloseRequested handler destroys
its **child container HWND**; our queued close removes the owning Tao window.
No upstream deferral mechanism is replaced. WebView drops before its window.
The event-loop target's strong owner stays outside the runner closure.

The explicit WebView2 environment and WKWebView configuration/store own browser
state. Upstream Windows does not retain the optional WebContext; WKWebView's
constructor does not use it. Per-view WebContexts were removed. The Windows
fixture verifies opener access, downloads and close behavior without them; Mac
functional lifecycle validation is still required. No COM initialization or
CoUninitialize calls were added; Tao retains its COM ownership.

Renderer failures are coalesced only while a failure event is queued. Consuming
that event clears `pending` **before** calling `load_url`; it never waits for a
successful page load. Offline, cancelled or indefinitely unfinished navigation
therefore cannot suppress the next renderer failure. The main view gets
at most two recovery requests during its lifetime. Failed popups close instead
of loading the main URL. Browser-process exit and exhausted/failed main recovery
close the views and show a fatal message outside native callbacks. There is no
watchdog, process restart, repeating timer or idle polling (`ControlFlow::Wait`).

## Navigation and remote code

The canonical start is `https://www.facebook.com/messages/`. Meta's announced
April 2026 retirement of messenger.com points users to Facebook messages.
Account-free checks on 2026-12-01 reached login on both origins, not conversations;
the Meta help page itself required login/returned a temporary-block response.
No cross-origin cookie/session/history continuity is assumed. Live login and
existing encrypted history remain release blockers.

HTTPS Messenger hosts (excluding l.messenger.com) and exact Facebook app hosts
with scoped messages/login/checkpoint/recovery/OAuth paths are internal. Facebook
home, profiles, watch, prefix lookalikes, credentials and nonstandard ports do not
become internal. This policy does not filter CDN/subresource requests.

Wry's URL-only callbacks do not expose gestures or initiating frames. Windows
reads NavigationStarting.IsUserInitiated plus the current top-document source,
and NewWindowRequested.IsUserInitiated plus OriginalSourceFrameInfo before Wry's
deferral discards metadata. External HTTP(S) dispatch is queued outside callbacks;
missing/out-of-scope metadata fails closed. `Source` is **not** the initiating
frame: a frame navigating the top document can pass the top-document scope check.
`IsUserInitiated` is browser activation metadata; host API navigation is also
classified as user initiated, and an onclick handler can open a popup. It cannot
separate every script action from deliberate physical input. `IsRedirected`
identifies a redirect hop, not the original click; such external hops are denied,
without retaining/replaying a gesture. Direct HTTP(S) links to Meta link shims
(`l.facebook.com`, `l.messenger.com`) are handed intact to the system browser;
the wrapper does not unwrap their query strings or follow redirects itself.
Native frame metadata may be unavailable
on older API-minimum runtimes, so external popup dispatch can be denied there.
No custom protocols, command lines or JS-to-Rust bridge are exposed. mailto/tel
and all other OS schemes are blocked in shared policy and native frame dispatch.
macOS lacks the corresponding Wry metadata adapter and currently fails closed
for external navigation; this functional limitation is an explicit release gate.
WebKit itself exposes `WKNavigationAction.navigationType` and `sourceFrame`, but
Wry 0.58.2 discards these before the URL-only callback. A JS click bridge would
not restore native provenance, and replacing Wry's delegates would be a larger,
unvalidated adapter. Neither is introduced in this stabilization pass. HTTP
attachment handling varies between download requests and navigation/new-window
requests; policy tests are not proof that real Messenger attachments work.

Only the existing blob-anchor integration script is injected. Explicit
`download` anchors retain names and page cancellation handlers, and native
window.open is unchanged. The fallback for blob anchors without `download`
stops further click propagation; it can bypass site preview/cancellation handlers
and still requires live attachment validation. It is not a general browser-compatibility guarantee.
Queued blob fallbacks carry a view/document generation and are rejected after
observed navigation or view closure. They use JSON escaping, no fetch/base64/file
buffers or retry loop. Browser execution remains asynchronous: navigation after
submission can still race script execution; browser blob lifetime/origin checks
remain authoritative. IsUserInitiated is browser activation metadata, not proof of physical input;
host ExecuteScript can lend activation to subsequent page work. All OS protocols
stay blocked. Strict physical-gesture guarantees for external HTTP(S) remain an
API limitation; tests must distinguish host evaluation from untrusted page timers.

## Downloads

Wry 0.58.2 installs an accepting download callback by default and sets
Handled=true. Our Windows handler restores Handled=false, preserving native
progress, cancel/resume and user-selected Open file. WebView2 owns transfers.
The API documents overwrite behavior if ResultFilePath exists, so removing all
name management would lose file-preservation guarantees.

One UI-thread registry serves main and popup downloads. RAII reservations cover
all setup-error paths. Parent directories are resolved; ordinary disk/UNC paths
are passed to Chromium (verbatim canonical prefixes produced FILE_FAILED in the
local fixture). Win32 ordinal case-insensitive comparison covers active Unicode
names. Trailing-dot/space aliases, device names and alternate streams are
rejected. Existing files cause numbered names retaining the original extension.
Completed and non-resumable interrupted operations release reservations;
resumable interruptions retain them until terminal state/operation destruction.
Callbacks capture no strong reference to their own COM download operation.

This is not a filesystem-atomic reservation. Other applications, filesystem
aliases not resolved by parent canonicalization, or a destination changed through
native UI can race the check. No file is deleted to reserve a name. Visual
cancel/resume/Open-file and real Messenger attachment tests are still required.

On macOS Wry synchronously borrows its FnMut download callback while waiting for
a bool/path. NSSavePanel.runModal nests the event loop and can reenter that borrow.
An asynchronous sheet cannot complete this synchronous public API. Fixing this
properly needs upstream asynchronous destination support or a separately validated
native adapter. The current save-panel path is provisional and remains a macOS
release blocker; no full WKDownloadDelegate/WKUIDelegate is introduced. Existing
files are rejected, never removed. Full progress/resume/cancel and scripted popup
closure also remain incomplete on macOS.

## Profile, dependencies and distribution

Windows requests the original LocalAppData/APP_ID root, holds native-instance.lock
and requests ExclusiveUserDataFolderAccess=true. Environment7.UserDataFolder is
resolved and compared with that locked root **before controller creation**.
Environment/policy overrides selecting another directory cause controlled failure;
no user policy is changed. Aligned absolute test overrides are supported. The
selected environment version is checked as well as loader availability (114+).
No process-name enumeration is needed for startup; no foreign process is killed.
Browser-managed schema upgrades are possible; rollback/session portability is not
promised. Diagnostics/lock do not inspect site records.

macOS uses a named persistent WKWebsiteDataStore (`MessengerDesktop`, macOS 14+).
Its OS-managed store is separate from the diagnostics/lock directory. The Windows
override is rejected there: it cannot isolate WebKit data. Use a disposable macOS
user account. Old experimental default WK stores are not migrated.

Windows uses `webview2-com`/`windows`; `windows::core` replaces the direct
windows-core dependency (the transitive crate remains). The direct ToolHelp
feature and legacy process enumeration were removed. objc2/AppKit/Foundation
remain for their actual classes, menus, save panel and native opener. Targeted
`cargo tree -e features` checks retain the required AppKit superclasses. No
browser optimization flags changed: empty additional arguments remove Wry's
SmartScreen-disable/autoplay overrides; GPU/cache/sandbox/isolation remain enabled.
MemoryUsageTargetLevel is reserved for a later controlled account experiment.

Windows CRT linkage remains explicitly static. Package scripts verify the signed
Evergreen bootstrapper. NSIS stages unique files on the destination volume, retains
the previous EXE/uninstaller through critical writes, checks errors and attempts
rollback; it never recursively deletes the install directory or touches profiles.
Temporary filename creation is checked before any copy/rename. A staged uninstall
registry subtree is switched using native `RegRenameKey` (Windows 10+); the old
subtree and both shortcuts remain available for rollback through the final write.
Setup/uninstall share a session mutex. Uninstall retains its repair executable
until shortcut and registry cleanup succeeds. Rollback failures retain backups
and report repair instructions. This is not a power-loss-atomic transaction;
disk/permission changes can also prevent rollback itself. The known legacy binary is removed only after
commit. Cargo is the version authority: build.rs checks Windows/plist metadata,
including the application manifest, and packaging passes Cargo's version to NSIS.
MSVC `/Brepro` removes varying link-time/PDB metadata; two local app rebuilds
with the same source/toolchain produced identical EXEs. This does not promise
reproducibility across different compilers, source paths or bootstrapper versions.
CI retains Windows x64, macOS ARM64
and Intel, pins Actions to SHA and sets bounded integration/job timeouts. No
automatic release/update, signing secrets or checked-in executables are added.

## Focused references

- [Meta help](https://www.facebook.com/help/messenger-app/804132271957789),
  [retirement announcement coverage](https://techcrunch.com/2026/02/19/meta-is-shutting-down-messengers-standalone-website/)
- [Wry 0.58.2 APIs/defaults](https://github.com/tauri-apps/wry/blob/wry-v0.58.2/src/lib.rs),
  [Windows implementation](https://github.com/tauri-apps/wry/blob/wry-v0.58.2/src/webview2/mod.rs),
  [WK download callback](https://github.com/tauri-apps/wry/blob/wry-v0.58.2/src/wkwebview/download.rs)
- [DownloadStarting/path overwrite contract](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2downloadstartingeventargs),
  [exclusive profile access](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2environmentoptions2),
  [actual data directory](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2environment7)
- [New-window gesture/frame contract](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2newwindowrequestedeventargs),
  [frame snapshot](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2newwindowrequestedeventargs3),
  [navigation activation/redirect contract](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2navigationstartingeventargs),
  [current top-document Source](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2),
  [WebKit navigation action](https://developer.apple.com/documentation/webkit/wknavigationaction),
  [Rust CRT linkage](https://doc.rust-lang.org/reference/linkage.html#static-and-dynamic-c-runtimes)

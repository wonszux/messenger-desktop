# Regression verification and release gate

Status is deliberately split between source implementation, automated local
checks, and real account/device checks. Passing a unit test or Cargo check does
not establish that Meta currently supports a login/calling flow in a WebView.

## Automated checks performed on Windows

- Baseline: 4 Rust tests and 16 JavaScript tests passed before edits.
- Native unit tests: URL policy (including spoofed hosts, schemes, authentication
  path boundaries, credentials, ports and encoded paths), blob script escaping,
  collision-safe download names, profile locking and bounded log rotation.
- All 16 original DOM test scenarios retained. Tests that previously required
  replacing window.open or rewriting modified clicks now assert that the native
  function/reference and page handlers remain untouched. Rust/native tests cover
  routing in their place. The VM DOM test does not implement a real browser.
- Windows local fixture probe uses the production window/WebView/platform factory
  and actual WebView2. In a brand-new test profile it maps a known local fixture
  to a Messenger HTTPS host, intercepting its own navigation only. No account,
  credentials, conversation records or IPC are used. It checks managed blank
  popup creation, same-origin opener document access, named/duplicate blob files,
  original-file preservation, unnamed blob anchor and window.open downloads,
  unchanged main URL, popup close cleanup, and native DownloadStarting.Handled=false.
  It requests minimize/restore and confirms the document remains alive; it does
  not visually verify the frame state, progress panel or message delivery.
- The fixture explicitly approves **only** multiple automatic downloads on its
  own synthetic origin, equivalent to granting that permission in a test. The
  production app leaves it to the browser/user. It does not grant camera/mic.
- fmt and Clippy with -D warnings passed on Windows. The workflow repeats these.
- PE import inspection of the final static-CRT release shows OS DLLs only; no
  VCRUNTIME140/VCRUNTIME140_1/MSVCP140 redistribution dependency remains.

Run the probe separately (Windows, not part of cargo test):

```powershell
$env:MESSENGER_DATA_DIR = Join-Path $env:TEMP ('messenger-probe-' + [guid]::NewGuid().ToString('N'))
cargo run --locked --example native-smoke
Remove-Item Env:MESSENGER_DATA_DIR
```

The probe refuses an existing directory or inherited WebView2 folder/argument
overrides that could defeat isolation. It saves harmless text fixtures only
under that new directory and leaves it for inspection. Its one test tick thread
is bounded to about one minute; the normal app has no such thread/timer. Initial
remote navigation can be cancelled by the fixture navigation and produce one
generic navigation diagnostic. Never apply the local mapping to a user profile.

On this host the Windows Computer Use helper failed to connect its native pipe.
Consequently no screenshot-based UI verification was completed. Native process
creation alone was not counted as Messenger readiness.

## Native macOS validation still required

The initial Windows→Apple cargo check failed because no Apple Objective-C
compiler/SDK was available. Additional type checks for aarch64/x86_64 Apple
targets used DOCS_RS=1, which makes the upstream exception-helper build script
skip its native compilation. Those checks and Apple-target Clippy are useful
for type/API mistakes only; they are **not native builds, linking or runtime
verification**. CI deliberately builds normally on real Mac runners without that
environment variable. CI execution/results are pending until the branch is run.
Use the packaged .app for Mac session and media tests: cargo run does not supply
the bundle's Info.plist usage descriptions or its distribution identity.

## Manual account and OS checklist (not performed)

Record OS, app revision, runtime version, result and any sanitized failure for
each row. Use disposable profiles/accounts where appropriate, never credentials
in automated tests. Do not copy tokens or message content into issue reports.

| Scenario | Windows | macOS |
|---|---|---|
| Open official Messenger; fresh login, 2FA, checkpoint, logout | Pending | Pending |
| Restart existing session; encrypted history/keys still usable | Pending | Pending; named-store design only |
| Switch conversations; back/forward and redirects | Pending | Pending |
| Normal, target=_blank, Ctrl/middle/Shift click external links | Pending | Pending; Command/middle/Shift |
| Internal auth popup, blank-then-populated popup, postMessage/return to opener | Local blank-popup probe passed; live auth pending | Pending |
| window.close closes popup, not main chat | Local probe passed | Missing Wry delegate hook; close manually |
| HTTP download with filename/target=_blank/modifiers | DOM metadata passed; real download pending | Pending |
| PDF/image/non-PDF/blob downloads with correct bytes/names | Local text blob probe passed; real attachments pending | Save-panel implementation untested |
| Progress, cancel, interrupted/expired attachment, retry and Open file | Native UI flag passed; visual/live behavior pending | Progress/in-flight cancel incomplete |
| Download duplicate name; simultaneous duplicate downloads | Sequential local probe/unit checks passed; simultaneous live pending | Unique destination enforced; actual panel pending |
| Ctrl/Command C/V/X/A, copy link/image, clipboard read prompt | Pending | Edit menu prepared; pending |
| File picker, drag/drop upload, cancel picker | Pending | Pending |
| Camera/mic allow and deny; voice/video call; incoming ring before first page interaction | Default permission/autoplay policy implemented; pending | Prompt + plist prepared; pending |
| Minimize/restore/maximize/resizing/close during idle and call | Programmatic min/restore probe passed; visual/call pending | Pending |
| Renderer crash, browser crash, network loss and recovery bounds | Implemented; fault injection pending | Content-exit callback prepared; pending |
| Missing/outdated runtime, denied/unwritable/locked profile, disk full | Lock unit tests passed; remaining failure injection pending | Lock tests/types only; remaining pending |
| Clean install, upgrade, custom install path, uninstall with data intact | Installer compiled; execution pending | Unsigned packaging prepared; native build pending |

## Production blockers

Complete Windows account/download/permission/call tests and existing-profile
continuity; run the installer upgrade/missing-runtime/uninstall matrix in a
disposable Windows user/VM; measure real Messenger startup/private memory/CPU
under equivalent sessions and cache conditions. Validate renderer recovery and
graceful process-tree shutdown. Mac release additionally requires native CI,
physical Apple Silicon and Intel checks, complete download UX and popup closure,
media entitlements validation, signing and notarization. No release is authorized
by completing these preparations alone.

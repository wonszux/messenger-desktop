# Verification and release gate

## Final stabilization from `b2e0047` (2026-12-01)

Branch `refactor/native-wry-tao`, input
`b2e004785260fa69d118d8367b5ac3858288aeb7`. The final audit started from the clean,
already-existing descendant `edda30f`; its recovery/installer fixes and recorded
evidence were preserved. Only this audit's additional script/document changes
remain local and uncommitted. No commit, push, merge, CI dispatch or release
publication was performed during this audit. Windows 11 Pro
10.0.26300, rustc 1.99.1, MSVC 14.51.36260.0, WebView2 158.0.4370.45, x64.
Only newly generated isolated WebView profiles were opened. No private account,
normal browser profile, cookies, session or conversation history was inspected.

| Priority / finding | Outcome |
|---|---|
| P1: `Recovery.pending` waited for successful navigation and suppressed later failures after offline/error/cancel | Pending now means only a queued event; cleared when consumed, before reentrant navigation; two lifetime attempts retained |
| P1: installer rolled files back but retained partial shortcut/registry writes | Stage complete registry metadata; retain/restore the original subtree and shortcuts through commit; check each temp allocation before use |
| P1: uninstall could remove its repair executable before metadata cleanup failed | Check cleanup before deleting the uninstaller; setup/uninstall share a mutex |
| P2: runtime sampler compared Chromium's directory to the WebView2 root and rounded fractional CPU deltas through `Math.Max(Int32, Int32)` | Compare the exact isolated `root/EBWebView` child, retain ancestry/path/creation-time checks, use double precision and sample wrapper CPU separately; discard the first CPU series |
| P2: `.NET MainWindowHandle` can select Tao's visible internal thread-event window, invalidating startup/close measurements | Test-only Win32 probe matches the actual static main-window class/title inside the verified owned PID; also confirms minimized/restored state |
| P2: profile-exclusion test cleanup still used `.CloseMainWindow()` despite the known Tao HWND ambiguity | Reuse the existing window probe, with process creation-time/path validation; reran all concurrency cases successfully |
| Measurement gap: private commit had no corresponding physical resident RAM observation | Sampler now records private working sets for the verified wrapper/tree; missing/exited members yield null, shared pages are not summed |
| P2: identical release relinks changed 19 PE metadata bytes | MSVC `/Brepro`; two local app rebuilds have identical SHA-256 |
| P2: Cargo version checks omitted Windows application manifest | Manifest version checked alongside RC/plist; MSRV check added to both Mac CI runners |
| API limit: top-navigation `Source` does not identify an initiating frame; activation does not prove a physical click | Documented precisely; no new JS bridge or delegate replacement, redirects are not granted inherited activation |
| Existing release gates: real account workflows and incomplete macOS external/download integration | Remain unverified/incomplete; no successful-feature claim |

Reviewed every tracked source, resource, script, test, workflow and document,
including dependency/feature trees for Windows x64 and both Apple targets.
No additional unused dependency/feature or obsolete tracked asset was established.
Removed only the obsolete `Recovery::completed` path, its Windows success reset
and macOS page-load callback/extra `Rc` owner. Existing icons, regression tests,
build-measurement scripts and historical measurements/architecture decisions stay.
Removed four obsolete untracked Tauri-generated JSON schemas from
`src-tauri/gen/schemas/` (ACL manifests, capabilities and duplicate desktop/Windows
schemas); these are regenerable build outputs, not session/history records.
The pre-existing untracked `src-tauri/target/` build artifacts were left untouched;
the Cargo target ignore rule now covers nested directories too, avoiding accidental
addition of historical build binaries.

| Local verification of this tree | Result |
|---|---|
| Rust tests / DOM tests | 13 / 16 passed |
| fmt / Clippy all targets with warnings denied | Passed |
| Windows MSRV 1.92.0 all-target check / release build | Passed |
| Production native fixture | Passed, including actual renderer crash -> failed recovery navigation -> second actual renderer crash -> successful recovery -> refusal of third attempt; actual browser-process crash and shutdown |
| New/old profile concurrency and native/native second instance | Exclusion and reopening passed; historical Tauri contender still hangs without creating a competing browser; no legacy production workaround added |
| Installer matrix | 32 passed: 27 staged-fault/success cases plus five real locked EXE/uninstaller/shortcut cases; original registry values/subkeys and unknown files preserved; active-Messenger preflight refused with exit 2 before creating install directory/metadata |
| CRT / bootstrapper / packaging | OS-only release imports, valid Microsoft bootstrapper signature, NSIS package built |
| Release EXE reproducibility | Two application-package rebuilds after clean gave identical SHA-256; same compiler, source path and cached dependencies |
| NSIS local repeatability | Two packages at the same output path with unchanged inputs/file metadata had identical SHA-256; packaging across rebuild/download timestamps or machines is not promised byte-reproducible |
| Live executable start / normal close | 18 accepted launches across the three builds; native main-window identity, restored/minimized state, normal exit and disappearance of owned WebView2 descendants checked. Page GUI/content was not verified |
| Runtime samples | See benchmarks.md and measurements.json; window appearance is not Messenger readiness |
| Native macOS build/package/runtime | No local Mac available; existing HEAD CI passed native ARM64/Intel MSRV, tests, Clippy and packaging; interactive runtime/features remain unverified |

The audit reran Rust/DOM checks, fmt, Clippy, Windows MSRV/release, the actual
renderer/browser crash fixture, all 32 installer cases, and profile exclusion
before and after its cleanup fix. A clean application-package release rebuild
still produced SHA-256
`a3ba3a6b73a3e2e74bbbd6b140d61abc2e8cd7b3aecfaad93c59212605fe133c`.
The production Rust, Cargo configuration, installer and icons required no further
changes: the recovery queue no longer depends on navigation completion, the
lifetime budget remains two, and staged file/registry/shortcut rollback passed.
No additional unused tracked files/dependencies/features were established or
removed in this audit. The original source fixes/removals above belong to the
existing `edda30f` descendant, not newly authored changes in this audit.
Fresh logs and isolated profiles are retained under ignored
`benchmark-results/audit-*`; current performance evidence is described in
`benchmarks.md` and `measurements.json`.

The network regression substitutes a rejected loopback-port request inside the
**fixture only**. Native NavigationCompleted reported failure and the next actual
renderer fault still dispatched. It is not a real Messenger offline/call test.
Installer tests compile the same NSIS source with dedicated registry/shortcut
names and controlled fault points, seed old-install file/registry sentinels, then
check rollback and successful install/uninstall. This proves neither live Tauri
session migration nor resilience to power loss/disk-full/unrecoverable ACL changes.

The Windows Computer Use helper again failed with native-pipe error 2 (file not
found) after retry and reinitialization. Therefore real clicks/modifiers, frame/redirect provenance,
visible login/readiness, native download-panel interaction and notification/call
UX were not observed in this run. The separate native benchmark probe can check
window identity/minimization/closure, but cannot verify page content or interactions.
Rust/DOM/native fixture tests do not substitute
for those checks. No system network, camera, microphone or privacy settings changed.

CI configuration retains pinned action SHAs, read-only token permissions, Windows
x64 and real macOS ARM64 (`macos-15`) / Intel (`macos-15-intel`) jobs
([GitHub runner labels](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)). Installer
regression tests now run after the isolated native probe. Current remote CI was
not dispatched by this audit. Read-only inspection confirmed existing HEAD
`edda30f`'s successful [run 46722845883](https://github.com/wonszux/messenger-desktop/actions/runs/46722845883):
Windows checks/fixture/installer matrix and native macOS ARM64/Intel
MSRV/check/Clippy/tests/package jobs all passed. That is native build evidence,
not an interactive Mac feature test; it also predates the local script/doc edits.
Stable Rust/runner images and the Evergreen bootstrapper are moving
inputs: this is locked-dependency building, not a byte-reproducible distribution
across machines/dates. No signing/notarization or publisher reputation is provided;
unsigned Windows binaries can trigger SmartScreen and unsigned/unnotarized Mac
bundles can be blocked by Gatekeeper. Do not prescribe disabling those protections.
No automatic updater/publication was added; distribution remains manual artifacts
with SHA-256 checksums. The unchanged version 1.0.0 is consistent across metadata;
a future public update should receive its own version after release approval.

### Short operator checklist (disposable account/profile)

In a separate PowerShell opened in this repository, start the current build with
a newly generated profile; close that shell after testing:

```powershell
$manualProfile = Join-Path $env:TEMP ('Messenger-manual-' + [guid]::NewGuid().ToString('N'))
$env:MESSENGER_DATA_DIR = $manualProfile
$env:WEBVIEW2_USER_DATA_FOLDER = $manualProfile
& ./target/release/messenger-desktop.exe
```

1. Log in yourself using a disposable test account, complete 2FA/checkpoints,
   restart and verify session/history, then logout/relogin. Never copy a live profile.
2. With a second consenting test participant, exchange messages/files, copy/paste
   text and images, test voice/video in both directions. Approve/deny camera/mic
   yourself and verify retry after denial. Check incoming calls and notifications
   while active/minimized and before the first page interaction.
3. Click normal links, Meta redirect links, Ctrl/middle/Shift links, HTTP/PDF/photo
   attachments and popup flows. Confirm expected browser/download behavior and
   that mailto/tel/custom protocols do not launch system handlers. Exercise an
   untrusted iframe requesting top navigation and new windows in a native fixture;
   record the API limitation instead of expecting a physical-click guarantee.
4. In native download UI, cancel, interrupt, reconnect/resume and Open a completed
   file. Preserve an existing same-name file. Disconnect/reconnect networking
   yourself during loading, download and a call; verify usable recovery/reload.
5. In a disposable Windows user/VM, install the original Tauri package, create a
   test session/history, close it, upgrade to native, reinstall, run twice and
   uninstall. Verify session/history before uninstall and profile preservation
   afterwards. Test missing/outdated WebView2, custom paths, locked files,
   read-only registry/shortcuts, disk-full and interrupted setup. Do not run both
   versions against one profile at once. Browser schema rollback is not promised.
6. On physical ARM64 and Intel Macs (separate test user), run native CI/build and
   package checks plus this entire feature matrix, WKWebView termination,
   save-panel reentrancy, permission prompts and Gatekeeper/signing/notarization.
   External dispatch and full download/popup UX are known incomplete gates.
7. For performance acceptance, use equivalent usable conversations and cache
   states, time visible readiness separately, include verified minimized CPU and
   at least a 30-minute message/call session. OS-cold startup requires a separate
   controlled reboot/cache protocol; a fresh profile is not a cold OS cache.

**Recommendation: NO-GO for merge to main; NO-GO for public release.** Local
stabilization checks alone do not close real-account regression and macOS gates.
Existing HEAD CI passed; reassess merge after the Windows operator matrix; public
cross-platform release also requires native Mac feature validation and resolving
its known incomplete behavior. Signing/notarization risks require an explicit
distribution decision. No user-account testing is authorized by this report.

## Earlier hardening evidence (retained; not current-tree validation)

Compilation, native fixtures and live account behavior are separate evidence.
The migration input was `cebbc4d1fdcbb0fe3238b9b968223d46ce1c1024` on
`refactor/native-wry-tao`; legacy comparison is `26ff3be`. The user supplied a
successful prior CI run [46528901186](https://github.com/wonszux/messenger-desktop/actions/runs/46528901186)
for Windows x64, macOS ARM64 and Intel. No remote workflow was started for these
local edits. That earlier result does not validate the current working tree.

## Native Windows fixture

```powershell
$env:MESSENGER_DATA_DIR = Join-Path $env:TEMP ('messenger-probe-' + [guid]::NewGuid().ToString('N'))
cargo run --locked --example native-smoke
Remove-Item Env:MESSENGER_DATA_DIR
```

Uses the production factory, registry, filename reservations, stale-blob handling,
recovery and native handlers. It requires a previously nonexistent dedicated
profile and rejects inherited WebView2 folder/argument overrides. Local fixture
mapping/responses are installed before first navigation; canonical recovery URLs
and favicon requests are answered locally too. No real Messenger account, IPC,
local server or browser security bypass is used. It retains its isolated files.

Verified: same-origin opener document access; managed blank popups; original
window.open semantics; named Unicode blob files and bytes; existing-file
preservation; duplicate/blob anchor and popup downloads; overlapping requests
from main and popup with the same filename; native cancellation and reservation
release; native Handled=false; popup limit;
repeated script/native close and registry removal; stale document-generation
rejection; timer-driven external-popup and mailto denial; minimize/restore
requests; actual renderer fault dispatch/reload; a second permitted recovery and
refusal of the third; actual browser-process failure dispatch and idempotent
shutdown. Popup failure policy was exercised synthetically on a real popup;
separate-process popup crash behavior still needs account/native validation.

DevTools Page.crash/Browser.crash are **test-only fault injection** against the
isolated environment, never a production recovery strategy or process killer.
The test has a bounded 90-second tick driver; production stays event-driven.
An earlier fixture failure exposed Chromium rejecting verbatim canonical paths
(FILE_FAILED); ordinary Win32 disk/UNC paths fixed actual downloads. A separate
probe error incorrectly mixed host ExecuteScript activation with page-script
provenance; the final negative gesture check runs from the fixture's own timer.
Computer-use inspected the fixture accessibility tree, but occlusion prevented
reliable screenshot-based panel verification. Handled=false is not proof of
visual progress, cancel/resume or Open-file behavior.

## Profile concurrency matrix

Build the unmodified legacy revision separately, then:

```powershell
cargo build --locked --examples
./scripts/test-profile-isolation.ps1 -LegacyExecutable C:/isolated-legacy/messenger-desktop-tauri.exe
```

The native `--profile-check` mode constructs a blank production WebView with no
navigation. Both environment overrides select one new dedicated test profile.
The legacy build uses WEBVIEW2_USER_DATA_FOLDER for isolation. Every case retains
its profile/logs; the script never opens the normal user profile.

| Order | Observed result |
|---|---|
| Legacy owner -> native contender | Native startup failed; legacy owner stayed alive; after close, native reopened the profile |
| Native owner -> legacy contender | No browser child for the legacy contender; legacy startup hung instead of controlled failure. Owner stayed alive and profile reopened after cleanup. **Controlled legacy rejection did not pass** |
| Native owner -> native contender | Second process failed on lock; owner retained; profile reopened |
| Actual environment directory differs from locked root | Refused before controller creation |

The hung legacy wrapper was the exact process launched from the isolated build
path. Test cleanup closed/terminated only that owned wrapper, never a renderer,
foreign Messenger process or system browser. New startup no longer enumerates
unrelated executable names. WebView2 exclusive-access semantics plus observed
exclusion protect the environment, but the old version's hang remains a legacy
startup/rollback limitation, not evidence of graceful failure in both versions.
System-policy overrides were not edited or injected; environment override and
actual-directory getter paths were exercised.

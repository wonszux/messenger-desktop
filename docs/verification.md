# Verification and release gate

Compilation, native fixtures and live account behavior are separate evidence.
The migration input was `cebbc4d1fdcbb0fe3238b9b968223d46ce1c1024` on
`refactor/native-wry-tao`; legacy comparison is `26ff3be`. The user supplied a
successful prior CI run [46528901186](https://github.com/wonszux/messenger-desktop/actions/runs/46528901186)
for Windows x64, macOS ARM64 and Intel. No remote workflow was started for these
local edits. That earlier result does not validate the current working tree.

## Local checks, 2026-12-01

Windows x64, Rust 1.94.0, MSVC Build Tools 2022 14.44.35207, static CRT and the
unchanged s/full-LTO/one-codegen-unit release profile. The initially auto-selected
MSVC 18 toolset lacked desktop CRT headers/libs; selecting the already installed
Build Tools 2022 resolved the build failure without changing project linkage.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked --all-targets -- -D warnings` | Passed |
| `cargo test --locked` | 12 passed |
| `cargo build --release --locked` | Passed |
| `node --test tests/*.test.mjs` | 16 passed |
| `cargo +1.92.0 check --locked --all-targets` | Passed on Windows; declared MSRV retained |
| Feature trees: Windows x64, macOS ARM64/Intel | Inspected; Wry/Tao versions unchanged, no framework/runtime additions |
| Apple ARM64/Intel `cargo check --all-targets` with `DOCS_RS=1` | Passed (including Clippy); **type checks only**, Objective-C helper compilation bypassed, no native linking/runtime claim |
| Windows native fixture | Passed; details below |
| Release PE imports | OS DLLs only; no VCRUNTIME/MSVCP140 prerequisite |
| NSIS compilation + Microsoft bootstrapper Authenticode | Passed; installer not executed against the user's installation |
| Runtime-measurement script parsing and no-window timeout | Passed; no RAM/CPU/energy improvement inferred |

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
cargo build --locked --example native-smoke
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

## Remaining release blockers / unperformed checks

Use disposable accounts/profiles; record OS, runtime, revision and sanitized
result. Do not copy tokens, keys, URLs or conversation content into diagnostics.

| Scenario | Windows | macOS |
|---|---|---|
| Fresh login, 2FA, checkpoint, logout at Facebook messages | Not performed; account-free requests reach login/block pages | Not performed |
| Existing session, encrypted history and restart/rollback continuity | Not performed; origin compatibility is not assumed | Named-store continuity/migration unverified |
| Message delivery, notifications, uploads, clipboard, camera/mic and voice/video calls, including minimized/incoming before first interaction | Not performed | Not performed; bundle/entitlement validation required |
| Real HTTP/PDF/photo/document attachments; native progress, cancel, interruption, resume, Open file; disk-full and setup-error injection | Local text files/registry tests only; full UX/failure matrix pending | Full download UX incomplete; NSSavePanel reentrancy needs upstream API/native device work |
| Genuine user clicks/modifiers, frame/redirect provenance, OAuth/postMessage and call popups | Fixture and policy tests only; live OS/account matrix pending | External dispatch and scripted popup close remain blocked/incomplete |
| Distinct-process popup crash and live-call failure recovery | Synthetic popup policy + isolated main/browser faults passed; live/shared-process effects pending | Device fault injection pending |
| Clean per-user install, partial-write/locked-file/power-loss upgrade, custom path, missing/outdated runtime, uninstall preserving data | Compiler/signature/import checks only; disposable user/VM required | Native install, signing/notarization pending |
| Real Apple builds of this working tree, physical ARM64 and Intel devices | Not applicable | Not performed locally; prior CI success applies to input revision only |
| Comparable startup/readiness, RAM, CPU, long sessions and energy | Not measured | Not measured |

The synchronous macOS download callback cannot safely host an asynchronous save
sheet through Wry's current bool/path API. No speculative full WebKit delegate is
added. Compilation alone does not qualify macOS support. No release is authorized
by passing this local checklist.

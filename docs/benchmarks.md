# Measurements and reproducibility

## Environment and baseline

Baseline commit: `26ff3be5f8fcc9aed0db7ae9bec9f3ae79047d47`. Windows 11 Pro
10.0.26300, WebView2 158.0.4370.45, rustc/cargo 1.99.1, x86_64 MSVC. Baseline
was also built and tested from a separate detached worktree. Original prebuilt
artifacts have no independently established provenance; their sizes are
separated from the rebuilt baseline. See baseline.json and measurements.json.

| Metric | Baseline Tauri | Native Wry/Tao | Interpretation |
|---|---:|---:|---|
| Historical executable | 3,119,616 B | n/a | Existing local artifact |
| Rebuilt executable, s/full LTO | 3,089,408 B | 940,544 B | Final native build uses static CRT; baseline uses dynamic CRT |
| Historical/new installer | 1,140,544 B | 2,176,334 B | New installer embeds signed Evergreen bootstrapper; old one fetched it |
| Windows direct build/runtime dependencies | 7 | 8 | Explicit libraries replace framework APIs |
| Windows reachable dependency packages | 250 | 102 | Unique Cargo package IDs, excludes app; includes build deps |
| Windows transitive packages excluding direct | 243 | 94 | Not a count of linked libraries or runtime processes |
| Portable lockfile packages excluding app | 473 | 259 | Includes other-target packages |
| Clean build, median of three | 172.381 s (171.339–178.492) | 52.701 s (52.093–53.128) | Fresh Cargo targets; warm registry/cache; shell wall time |
| Controlled title edit release rebuild, median of three | 86.038 s (83.845–88.653) | 10.786 s (10.726–10.787) | Reuses dependencies; release incremental compiler remains off |
| First unchanged follow-up after clean build, median of three | 81.222 s (80.171–83.536) | 0.589 s (0.569–0.605) | Baseline recompiles app again; not a steady no-op |
| Steady no-change build, median of three | 0.918 s (0.909–1.003) | 0.541 s (0.522–0.567) | Existing settled target; includes Cargo overhead |
| Installed app footprint | Not measured | Not measured | Installer not run on the user's installation |
| Cold/warm start and actual Messenger readiness | Not measured | Not measured | Native window creation is not web app readiness |
| Wrapper and full-tree private bytes | Not measured comparably | Not measured comparably | Working set is not private bytes |
| CPU active/idle/minimized, long-session growth | Not measured | Not measured | Requires equivalent session/cache and account scenarios |
| Graceful process-tree exit | Not measured | Local fixture tree exited | Real-account and crash cases pending |

No RAM, CPU, call reliability or Messenger startup improvement is claimed from
binary/dependency size alone. An earlier isolated native startup exposed a
responsive process and WebView2 children, but this was not a comparable GUI
benchmark. No cookies, encryption keys, history or real account data were read.

## Build profile experiment

The requested starting release profile (s, full LTO, one codegen unit, abort,
strip) is retained. The measurement script compares 2/3/s/z with thin/full LTO
without changing Cargo.toml, using three fresh target directories per option
and three immediate no-change builds. It records wall seconds and EXE bytes,
then reports median and min/max. A fresh Cargo target is a clean compilation,
not an OS-cold filesystem/cache condition. Registry/download caches remain warm.
The baseline performs an additional app rebuild on its first unchanged follow-up;
the cause was not fully isolated. Subsequent settled no-op builds are reported
separately. Do not equate that first follow-up with general incremental latency.
The separate rebuild script changes the same visible window-title literal in
isolated sources three times, restoring the exact bytes afterwards. It measures
an application-only release rebuild, not Rust's debug incremental compiler.

The following exploratory profile runs preceded the final static-CRT deployment
fix. Each uses three clean targets and the dynamic CRT. Final before/after
numbers above are remeasured for the deployed static-CRT s/full build.

| Native profile (dynamic CRT exploration) | EXE bytes | Clean build median s | Min–max s |
|---|---:|---:|---:|
| s / full LTO | 825,856 | 57.629 | 54.272–58.313 |
| s / thin LTO | 867,840 | 55.666 | 54.983–57.908 |
| 2 / thin LTO | 959,488 | 57.424 | 56.026–58.978 |
| 3 / thin LTO | 987,136 | 57.841 | 56.301–59.855 |
| z / thin LTO | 820,224 | 52.186 | 50.474–54.119 |

z/thin saved only 5,632 bytes against s/full in that exploration. Without runtime
evidence, this does not justify replacing the starting profile. The static CRT
adds 114,688 bytes versus the initial s/full build, in return for removing the
undeclared VC++ DLL prerequisite. The earlier preliminary single build/rebuild
timings remain in baseline.json; they are not used as the controlled comparison.

```powershell
./scripts/measure-builds.ps1 -Manifest Cargo.toml -BinaryName messenger-desktop
./scripts/measure-builds.ps1 -Manifest C:/path/to/baseline/src-tauri/Cargo.toml -BinaryName messenger-desktop-tauri -OutputDirectory benchmark-results/baseline-builds
./scripts/dependency-counts.ps1
./scripts/measure-rebuilds.ps1 -Manifest C:/isolated-source/Cargo.toml -TitleSource C:/isolated-source/src/window.rs -TargetDirectory benchmark-results/rebuild-cache
```

Each run uses its own GUID target directory and deletes only that generated
directory after validating that it stays inside the measurement workspace.
Use -KeepTargets to retain artifacts. Run baseline and candidate sequentially,
on AC power with similar background load, and record toolchain, runtime, OS and
power mode. No UPX or executable packer is used.
The measurement scripts change to the selected manifest's directory so this
checkout's Cargo config cannot accidentally alter the baseline's linkage flags.

## Runtime measurement protocol

The repeatable script collects process-tree private bytes, wrapper private bytes,
wrapper threads and CPU-second deltas, with process identity/ownership checks.
The final audit also adds private resident working-set bytes from Windows
`Win32_PerfRawData_PerfProc_Process.WorkingSetPrivate`, matched only to verified
member PIDs. Missing/exited members produce null resident fields. These pages
exclude shared resident pages; they can be summed without counting shared pages
multiple times, but are not the complete physical footprint including shared code.
The additional CIM counter query adds sampling overhead and may lag the process
snapshot; do not combine this series with the older sampler's CPU series.

Run the sampler with:

```powershell
cargo build --locked --example runtime-window
./scripts/measure-runtime.ps1 -Executable ./target/release/messenger-desktop.exe -AutomaticPhases -OutputDirectory benchmark-results/native-runtime
./scripts/measure-runtime.ps1 -Executable C:/path/to/baseline.exe -AutomaticPhases -OutputDirectory benchmark-results/baseline-runtime
```

It creates fresh isolated directories per round, runs fresh-profile then
warm-profile launches sequentially, and applies both MESSENGER_DATA_DIR and the
engine's WEBVIEW2_USER_DATA_FOLDER override so the unmodified baseline can be
isolated too. Verify the actual runtime folder before any account benchmark.
Profile-fresh is not equivalent to an OS-cold start. Never point the script at
a live profile or run competing instances. For an authenticated comparison use
explicitly prepared disposable sessions and document the state; never export
tokens or encryption material to the measurements.

Automatic phases restore/minimize the owned main window with a test-only Win32
probe, checking `IsIconic`; they do not prove foreground focus or page readiness.
The probe filters the static title/class within the verified test PID and is not
linked into the production EXE. `.NET MainWindowHandle` can select Tao's visible
internal thread-event window and must not be used to close the test application.
Interactive phases still let an operator choose the state instead. No
foreground/minimized state is guessed from private bytes. Actual web readiness
must be timed separately against a consistent visible criterion (conversation
list usable and expected history loaded), across at least three repetitions.
The script deliberately leaves messengerReadyMs null rather than substituting
main-window time (including helper startup/polling overhead), page-load completion
or process existence. It records binary/helper hashes and refuses an EXE changed
between launches. CPU subtraction uses a floating-point zero: PowerShell selects
an integer Math.Max overload for `Max(0, fraction)`, silently rounding small CPU
deltas away.

Compute CPU from tree CPU-second delta divided by the **actual** elapsed interval;
report percent of one logical CPU and optionally normalize by processor count.
Discard the first delta in every phase. Report per-run medians and range across
runs; retain raw samples. Sum private bytes only for descendants of the isolated
wrapper, not all WebView2 processes. Do not sum shared working sets. GUI sampling
and background app activity can perturb startup: describe that overhead.
The one-second process snapshots can miss short-lived workers that start and
exit between samples; use these as sampled measurements, not an ETW CPU trace.

For long sessions use SampleSeconds up to 3600 and observe delivery/calls while
minimized. After requesting normal close the script waits for the wrapper and
checks the identities of owned descendants, stopping rather than starting the
next profile run if survivors remain. Abnormal early exit is not a successful
benchmark. No arbitrary Chromium flags, cache clearing, GPU changes or suspension
are used. Compare changes in memory target only after real call/delivery tests.

## Post-migration hardening comparison (2026-12-01)

Compared input `cebbc4d1fdcbb0fe3238b9b968223d46ce1c1024` with the local hardening
sources using Rust 1.94.0, MSVC 2022 14.44.35207, x64, static CRT and identical
s/full-LTO/one-codegen-unit/abort/strip configuration. Both comparison builds use
the **input commit's icons**. Separate snapshots were used; no live profile or
repository history was changed.

| Artifact | Bytes |
|---|---:|
| Input native EXE, rebuilt locally | 948,736 |
| Hardened EXE, identical original icon resources | 955,904 |
| Difference attributable to this source/configuration comparison | +7,168 (7 KiB) |
| Current working-tree EXE with separately changed icons | 921,600 |
| Current NSIS installer with those icons and signed bootstrapper | 2,177,069 |

The ico/icns replacements and new SVG appeared concurrently in the working tree
and were preserved. Their size effect is separate from this hardening work;
the smaller current EXE is **not** evidence that the Rust changes reduced size.
Historical tables/JSON above are retained as historical measurements, not mixed
with this new toolchain/assets comparison. No RAM/CPU/energy benefit was measured.
Local comparison binaries, raw feature trees and dedicated test profiles are
retained under ignored `benchmark-results/` for inspection, not checked in.

The runtime sampler now fails when no native window appears by its deadline;
a bounded no-window helper verified that failure path locally. A window handle
still is not Messenger readiness (`messengerReadyMs` remains null). Cumulative
CPU of surviving processes is a separate field from interval CPU deltas; the
first sample and samples lacking a valid CPU baseline report a null delta.
`sampleIntervalSeconds` records the actual interval. Process ancestry, creation
time, executable path and the browser's exact isolated data-folder argument are
verified. Inconsistent identity aborts the sample. Abnormal cleanup requests
normal wrapper closure and retains evidence; it never force-kills renderers or
unrelated browsers. Sampling can still miss short-lived exited workers and is
not an ETW accounting trace. Comparable account/session performance remains
unmeasured; memory-target experiments remain deferred.

## Final stabilization measurements (input `b2e0047`, 2026-12-01)

These are account-free Windows observations, not an authenticated Messenger
benchmark. The table was refreshed in the final audit of existing HEAD `edda30f`
using the same verified EXE hashes. The earlier series remains in
`measurements.json.finalStabilization`; the fresh series, ranges and sampler hash
are in `measurements.json.finalAudit`. Historical source snapshots (including
icons) matched 30 original Tauri and 22 first-native inputs without differences.
All three source revisions were rebuilt locally with rustc 1.99.1,
MSVC 14.51.36260.0, WebView2 158.0.4370.45, Windows 11 10.0.26300 and the same
s/full-LTO/one-codegen-unit profile. Tauri uses its original dynamic CRT and CLI
2.11.1 packaging; native uses the deployed static CRT. Original assets per revision
were retained; current icons already differed from `cebbc4d` before this task.

Three fresh/warm profile pairs per version ran sequentially, with ten samples
after restore and ten after verified native minimization. Each per-run summary
uses the last five samples of a phase, then the table takes the median of those
three summaries. CPU uses actual elapsed intervals and percent of one logical
CPU (the machine has 12). No other application's WebView2 process was included.
Every accepted launch ended normally and its verified descendants disappeared.
The probe was extended for Tauri's window class/visibility semantics; exact tool
hashes are retained. The successful production native EXE hash stayed unchanged.

| Metric | `26ff3be` Tauri | `cebbc4d` first native | Stabilized |
|---|---:|---:|---:|
| EXE bytes | 3122176 | 940544 | 914432 |
| NSIS bytes | 1098900 | 2176516 | 2175153 |
| Native main-window ms, fresh / warm profile | 66.54 / 70.59 | 58.48 / 57.40 | 45.03 / 45.58 |
| Wrapper private commit MiB, warm / restored | 3.91 | 3.48 | 3.53 |
| Whole-tree private commit MiB, warm / restored | 241.00 | 242.64 | 453.80 |
| Wrapper private resident RAM MiB, warm / restored | 2.95 | 2.51 | 2.56 |
| Whole-tree private resident RAM MiB, warm / restored | 118.38 | 121.07 | 232.19 |
| Wrapper CPU % of one logical CPU, warm / restored | 0.00 | 0.00 | 0.00 |
| Tree CPU % of one logical CPU, warm / restored | 0.78 | 0.00 | 2.87 |
| Wrapper CPU % of one logical CPU, warm / minimized | 0.00 | 0.00 | 0.00 |
| Tree CPU % of one logical CPU, warm / minimized | 0.26 | 0.26 | 0.26 |
| Process count in reported warm samples | 7 | 7 | 8 |

The native-window timer includes helper process/polling overhead and is not
usable UI readiness or an OS-cold start. Private **commit** is separate from
private resident RAM; shared working sets are not summed. WebView2 combines browser
engine and page costs; those two costs were not independently isolated. Restored
means no scripted interaction, not a confirmed idle conversation or foreground focus.
Zero CPU deltas are quantized observations over short intervals, not a zero-cost
guarantee. Full per-run summaries, metadata, artifact and source hashes are in
`measurements.json`; raw profiles/samples remain under ignored `benchmark-results/`.

Against first native, the current EXE differs by -26,112 bytes and the packaged
installer by -1,363 bytes; against rebuilt Tauri, -2,207,744 and +1,076,253 bytes.
This audit changed neither production sources nor icons, and the EXE hash stayed
identical. The previous current installer was 2,175,091 bytes; repackaging the
same production code yielded 2,175,153 bytes. Installer byte reproducibility is
not asserted across changed source timestamps/toolchains. Two subsequent packages
at the same output path with unchanged inputs/file metadata matched SHA-256
`d104ac06741e582c319d56ae2186a09850283175543307c23020f06729414ed6`
(2,174,855 bytes); the intervening EXE rebuild changed file metadata while
preserving EXE bytes. The native/legacy bootstrapper strategy and historical icon changes
prevent attributing size differences solely to the Rust wrapper changes.

The start documents differ: historical versions use Messenger, while current code
uses Facebook messages. Network/page state and workstation background load are
not controlled sufficiently for a causal comparison. In particular, the larger
current WebView tree is not attributed to the Rust stabilization, and smaller EXEs
are not attributed solely to source changes because the historical icons differ.
The native installer embeds the signed 1,841,888-byte Evergreen bootstrapper; the
legacy installer obtains runtime prerequisites differently. No authenticated
startup, RAM, CPU or energy improvement is established by these observations.

Preliminary CPU deltas were invalid because PowerShell selected integer Math.Max;
preliminary close/start timing also used the wrong visible Tao helper HWND. Those
series and diagnostic builds are discarded, not averaged into this table. Real
Messenger readiness, OS-cold startup, resident RAM, a long authenticated session
and macOS device performance remain unmeasured release gates. Historical tables
above remain historical evidence, with their original toolchains/configurations.

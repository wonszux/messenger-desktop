# Building and distribution

## Windows

Use the root Cargo commands in README. The Windows build script embeds the ICO,
version information, asInvoker execution level and DPI-awareness manifest.
The normal output is one executable; no browser engine is bundled.
The provided Cargo config statically links the Windows CRT. The final PE imports
were inspected to avoid an undeclared Visual C++ redistributable requirement;
CI rejects accidental VCRUNTIME/MSVCP140 imports. A clean Windows VM install is
still required to validate the complete installer/runtime flow.

Install standard [NSIS](https://nsis.sourceforge.io/) 3.x separately and run:

```powershell
./scripts/package-windows.ps1
# If NSIS is not on PATH:
./scripts/package-windows.ps1 -Makensis 'C:/Program Files (x86)/NSIS/makensis.exe'
```

The script downloads Microsoft's official Evergreen bootstrapper over HTTPS,
requires a valid Microsoft Authenticode signature and embeds it in
`dist/Messenger_1.0.0_x64-setup.exe`. Installation requires internet only if the
runtime is missing. This makes the installer larger than the historical Tauri
installer that downloaded its bootstrapper at install time. The bootstrapper is
not a bundled Chromium runtime. No Tauri cache, CLI, bundler or NSIS plugin is
required; the local audit used an already available standard NSIS executable.
`dist/SHA256SUMS` records hashes for the EXE and installer.

NSIS requests user execution, installs under %LOCALAPPDATA%\Messenger by default,
and uses HKCU uninstall key Software\Microsoft\Windows\CurrentVersion\Uninstall\Messenger,
matching the old product. It honors the old InstallLocation (including quoted
values), checks both old/new running process names, copies the new executable
before removing the known old binary, replaces shortcuts/uninstaller, and never
deletes the app data directory. Uninstall deletes only known program files and
shortcuts; RMDir is nonrecursive. Custom/unrecognized files remain intact.

Runtime detection follows Microsoft's Evergreen registry product ID in the
32-bit machine/per-user view. The signed bootstrapper runs /silent /install as
the current user; detection is repeated afterwards and a failed installation
aborts before installing the app. The installer requires Runtime 114+ for
ICoreWebView2_18 and invokes the official setup for absent/older registrations.
Keep Evergreen current; 114 is an API minimum, not a current security baseline.
If an obsolete installed runtime
cannot initialize the app, update WebView2 from Microsoft and retry.

Installer compilation has been verified. Clean installation, upgrade over the
legacy installer, uninstall, locked-file/running-process behavior and the missing
runtime path require a disposable Windows user/VM before publication. None of
these installers were executed against the user's installed Messenger.

## macOS (prepared, not release qualified)

On a real Mac with Xcode command line tools:

```sh
MACOSX_DEPLOYMENT_TARGET=14.0 cargo test --locked
sh scripts/package-macos.sh
```

The script builds for the native host architecture and creates unsigned
dist/Messenger.app with the executable, ICNS, bundle identity and camera/microphone
usage declarations in Info.plist. CI uses both macos-15 (Apple Silicon) and
macos-15-intel runners. Each produces a separate architecture artifact; no
universal-binary support is claimed. AppKit's responder chain supplies Command
editing/quit shortcuts.

Distribution outside development still needs a Developer ID signing policy,
hardened-runtime/WebKit camera/audio entitlements validation, codesign validation,
notarytool submission and stapling. No certificates, entitlements guessed to
disable library validation, signing secrets or automatic notarization are added.

## CI and releases

.github/workflows/ci.yml runs fmt, Clippy, Rust tests, existing JS tests, a local
native fixture probe and a Windows release/NSIS build. Native Mac jobs check,
lint, test, build and package on Intel and Apple Silicon. Standard public-repo
GitHub runners are used; there is no external build service. The workflow has
read-only repository permissions and uploads unsigned build artifacts only.
Its native Mac runs have not been executed from this local environment.

After review and explicit release authorization: run the workflow, download and
verify the artifacts, complete docs/verification.md, sign as appropriate, and
manually attach the tested installer and checksums to a GitHub Release. There
is no automatic release, updater, merge, or push in this change. Generated EXEs
are ignored; the old checked-in installer is removed without rewriting history.

References: [Microsoft WebView2 distribution](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution),
[SDK 1.0.1823.32 / Runtime 114](https://learn.microsoft.com/en-us/microsoft-edge/webview2/release-notes/sdk/1-0-1823-32),
[GitHub runner architectures](https://docs.github.com/en/actions/reference/runners/github-hosted-runners).

# Persistent data and upgrades

The inspected Tauri 2.11.1 manager defaults Windows WebView user-data-directory
to local-data-dir plus the configured identifier. The observed installed profile
at audit time was `%LOCALAPPDATA%\com.fabia.messenger-desktop\EBWebView`.
The configuration did not set a profile name, a custom directory or incognito.

The native app resolves LocalAppData with SHGetKnownFolderPath, appends the same
identifier and supplies that **root**, not the EBWebView child, to WebContext and
CreateCoreWebView2EnvironmentWithOptions. It keeps the unnamed default WebView2
profile. The app ID remains com.fabia.messenger-desktop for Windows and the future
macOS bundle. Matching directory, engine and profile identity—not merely the app
identifier—is the compatibility basis.

The same browser store therefore remains responsible for cookies, localStorage,
IndexedDB, service workers, cache and locally stored encrypted-message material.
No app code reads, rewrites, exports or copies those records. The existing user's
profile contents were not inspected. Session continuity and encrypted history
are still **unverified on a real account**. Engine-managed schema updates on
opening a profile are possible with any Evergreen runtime; do not promise
backward compatibility with an older browser runtime.

The app holds an OS file lock on native-instance.lock for its lifetime. Windows
also creates the WebView2 environment with ExclusiveUserDataFolderAccess=true,
so another environment cannot concurrently share its profile, including a legacy
app that does not honor the new lock. Startup checks the legacy executable name
as an extra user-friendly guard. Popup views share the same environment instead
of opening a second profile. Locks release when their owning process exits.

No directory migration is necessary. To roll back, close the native app and use
the original application/runtime with the same data root. No automatic backup or
rollback copies of secrets are made. Never run two versions on the profile at
once. If making an offline backup yourself, close all owning WebView processes
first and secure the entire directory; copying only cookies or IndexedDB is not
a valid encrypted-history migration strategy.

For isolated Windows testing, set MESSENGER_DATA_DIR to an absolute, separate
directory. It is an advanced developer override, not an account switcher.
WebView2 also honors its own WEBVIEW2_USER_DATA_FOLDER environment override;
the runtime benchmark uses that for the unmodified baseline. Do not set either
override to a live profile during tests. No profile is deleted automatically.

macOS uses a named persistent WKWebsiteDataStore with fixed identifier bytes
`MessengerDesktop` (macOS 14+), and AppKit bundle identity. App diagnostics/lock
use ~/Library/Application Support/com.fabia.messenger-desktop. WebKit owns the
store's actual OS-managed location. A Windows WebView2 profile is not portable to
WebKit. Existing experimental Tauri macOS default stores are not migrated to this
named store; preserve them, and plan any migration only after device testing.
The Windows directory override is rejected on macOS because it cannot isolate
a WKWebsiteDataStore. Use a separate macOS user account for benchmarks.

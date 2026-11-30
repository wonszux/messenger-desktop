# Link and attachment handling

## Routing

The shared Rust URL policy returns Internal, External, Blob or Blocked. HTTPS
Messenger hosts and scoped Facebook login/messaging paths stay in WebView. Other
HTTP(S), mailto and tel destinations use native system dispatch. data, file,
javascript, about (outside managed blank popups), unknown OS schemes and blobs
without an allowed HTTPS app origin are blocked. Subresource/CDN/API requests
are not filtered by this document-navigation policy.

Normal navigation, redirects and JavaScript navigations pass Wry's navigation
handler. target=_blank and window.open pass its native new-window handler.
Internal/about:blank popups are constructed with the opener's environment or
WebKit configuration, preserving window references. External popups are denied
inside the app after handing the validated URL to the OS. There is no global
window.open override and no JS rerouting of ordinary/modified external links.
Ctrl/middle/Shift/Command behavior still needs live browser/OS regression checks.

The only injected click handler converts blob anchors lacking a download
attribute into a synchronous temporary download anchor in the same document.
Existing download attributes, including empty values and Unicode filenames, are
left intact and page handlers can cancel them. Native blob navigation/popup
fallbacks cancel the requested navigation and send a Tao event identifying the
originating view. That view evaluates an anchor script with JSON-escaped URL.
No IPC, fetch/base64 conversion, Rust file buffers or early blob revocation is
involved. Revoked or cross-document inaccessible blobs cannot be recovered;
request the attachment again. Unknown MIME types are never renamed to PDF.

## Windows native download adapter

The inspected Wry 0.58.2 WebViewAttributes::default installs Some(accept) as its
started callback. Its DownloadStarting handler sets ResultFilePath and
Handled=true even when the application did not supply a callback. Removing
Tauri does not remove this behavior.

After build(), the Windows adapter registers a handler that leaves cancellation
intact and restores Handled=false. It also checks the suggested file path and
in-flight names, selecting a numbered filename with the original extension when
needed. It never removes an existing file or executes a downloaded file. The
in-flight set is released on terminal StateChanged notifications; each completion
callback unregisters itself and holds no reference back to its download operation.
WebView2 owns the transfer and provides progress, cancellation, failure/retry
status, destination selection and user-initiated Open file in its download UI.
This includes HTTP(S) and blob downloads in the current authenticated context.
No second downloader or network stack exists.

The local native probe verified actual downloaded text bytes, Unicode names,
sequential duplicate names with first-file preservation, blob links with/without
download, window.open(blob), and Handled=false after Wry's handler. It explicitly
approves multiple automatic downloads for the synthetic fixture origin only.
Real Messenger PDF/photo/document transfers, network failures, cancellation,
simultaneous downloads and visual progress/Open file remain manual checks.
A successful evaluate_script call alone is not reported as a successful download.

## macOS (provisional)

Wry's WKDownload delegate is used directly, with NSSavePanel supplying a path
before transfer and the Wry completion callback reporting success/failure in the
bounded diagnostics log. Cancelling the save panel rejects the download. Wry
preselects a collision-free suggested name; choosing another existing path is
rejected rather than deleting that file. Open the saved file yourself in Finder;
the application never launches it automatically.

Wry does not expose a complete progress/resume/in-flight cancellation UI or a
completion path on macOS. Those UX capabilities are not implemented here. Native
Mac tests are required for blobs, save panels, naming, permissions and error
behavior, and full download UX is a macOS release blocker. Scripted popup closure
also requires a WKUIDelegate webViewDidClose adapter; current Mac popups can be
closed using their window controls.

## Verification

Run the root checks in README plus the separate native fixture command in
[verification.md](verification.md). For account testing retain the original
regression checklist:

1. Open Facebook home/profile/post, Instagram, Google and l.facebook.com links
   normally and with modified/new-tab clicks. Expect exactly one system action
   and an unchanged conversation.
2. Fresh login, 2FA/checkpoint and return to Messenger. Test popup references,
   blank-then-populated windows, postMessage and Facebook /messages/ navigation.
3. Download a real PDF, image and non-PDF document, including the same name twice
   and concurrently. Check bytes, extensions and no pre-existing file loss.
4. Observe progress, cancel, retry and an expired/offline attachment; verify the
   conversation remains usable, then explicitly choose Open file.
5. Test blob anchor with/without download, window.open(blob) and location.href=blob.
6. Test a genuine same-origin HTTP(S) download anchor with filename,
   target=_blank, Ctrl/Shift/Command/middle click. Cross-origin download
   attributes can be ignored by browser policy; do not bypass that restriction.

References: [Wry defaults](https://github.com/tauri-apps/wry/blob/wry-v0.58.2/src/lib.rs),
[Wry WebView2 source](https://github.com/tauri-apps/wry/blob/wry-v0.58.2/src/webview2/mod.rs),
[WKDownload delegate source](https://github.com/tauri-apps/wry/blob/wry-v0.58.2/src/wkwebview/download.rs),
[WebView2 download event](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2downloadstartingeventargs).

Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include LogicLib.nsh
!include x64.nsh
!include StrFunc.nsh
!include FileFunc.nsh
!include WordFunc.nsh
${StrCase}
${UnStrCase}
!ifndef APP_EXE
  !error "Pass /DAPP_EXE=absolute-path"
!endif
!ifndef WEBVIEW_BOOTSTRAPPER
  !error "Pass /DWEBVIEW_BOOTSTRAPPER=verified-Microsoft-bootstrapper"
!endif
!ifndef OUTPUT
  !define OUTPUT "Messenger_${APP_VERSION}_x64-setup.exe"
!endif
!ifndef APP_VERSION
  !error "Pass /DAPP_VERSION from Cargo metadata"
!endif
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Messenger"
!define WVKEY "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
; ICoreWebView2_18 was released with SDK 1.0.1823.32 / Runtime 114.
!define MIN_WEBVIEW "114.0.0.0"
Var NewExe
Var BackupExe
Var NewUninstaller
Var BackupUninstaller
Var InstalledUninstaller
Name "Messenger"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Messenger"
Icon "..\resources\icon.ico"
UninstallIcon "..\resources\icon.ico"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; NSIS is a 32-bit process. PROCESSENTRY32W is 556 bytes, exe offset 36.
; Check both binary names without terminating any running process.
!macro CheckProcesses PREFIX
Function ${PREFIX}CheckProcesses
  System::Call 'kernel32::CreateToolhelp32Snapshot(i 2, i 0)p.r0'
  ${If} $0 == -1
    MessageBox MB_ICONSTOP "Could not check running applications. Please retry."
    Abort
  ${EndIf}
  System::Alloc 556
  Pop $1
  ${If} $1 == 0
    System::Call 'kernel32::CloseHandle(p r0)'
    Abort "Could not allocate process-check buffer."
  ${EndIf}
  System::Call '*$1(i 556)'
  System::Call 'kernel32::Process32FirstW(p r0, p r1)i.r2'
  ${If} $2 == 0
    System::Free $1
    System::Call 'kernel32::CloseHandle(p r0)'
    Abort "Could not enumerate running applications."
  ${EndIf}
  ${DoWhile} $2 <> 0
    IntOp $3 $1 + 36
    System::Call '*$3(&w260 .r4)'
    !if "${PREFIX}" == "un."
      ${UnStrCase} $4 $4 "L"
    !else
      ${StrCase} $4 $4 "L"
    !endif
    ${If} $4 == "messenger-desktop.exe"
    ${OrIf} $4 == "messenger-desktop-tauri.exe"
      System::Free $1
      System::Call 'kernel32::CloseHandle(p r0)'
      MessageBox MB_ICONSTOP "Close Messenger before installing or uninstalling."
      Abort
    ${EndIf}
    System::Call 'kernel32::Process32NextW(p r0, p r1)i.r2'
  ${Loop}
  System::Free $1
  System::Call 'kernel32::CloseHandle(p r0)'
FunctionEnd
!macroend
!insertmacro CheckProcesses ""
!insertmacro CheckProcesses "un."

Function .onInit
  SetShellVarContext current
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "This build requires 64-bit Windows."
    Abort
  ${EndIf}
  SetRegView 64
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  ${If} $0 != ""
    StrCpy $1 $0 1
    ${If} $1 == '$\"'
      StrCpy $INSTDIR $0 -1 1
    ${Else}
      StrCpy $INSTDIR $0
    ${EndIf}
  ${EndIf}
  Call CheckProcesses
FunctionEnd

Function un.onInit
  SetShellVarContext current
  SetRegView 64
  Call un.CheckProcesses
FunctionEnd

Function DetectWebView2
  SetRegView 32
  ReadRegStr $0 HKLM "${WVKEY}" "pv"
  ReadRegStr $1 HKCU "${WVKEY}" "pv"
  ${VersionCompare} $0 $1 $2
  ${If} $2 == 2
    StrCpy $0 $1
  ${EndIf}
  ${VersionCompare} $0 "${MIN_WEBVIEW}" $2
  ${If} $2 == 2
    StrCpy $0 ""
  ${EndIf}
FunctionEnd

Section "Messenger"
  Call CheckProcesses
  Call DetectWebView2
  ${If} $0 == ""
    InitPluginsDir
    SetOutPath "$PLUGINSDIR"
    File /oname=MicrosoftEdgeWebview2Setup.exe "${WEBVIEW_BOOTSTRAPPER}"
    ExecWait '"$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe" /silent /install' $1
    Call DetectWebView2
    ${If} $0 == ""
      MessageBox MB_ICONSTOP "A compatible WebView2 Runtime (114+) could not be installed. Update it from Microsoft's website, then retry."
      Abort
    ${EndIf}
  ${EndIf}
  SetRegView 64
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  ClearErrors
  File /oname=messenger-desktop.exe "${APP_EXE}"
  WriteUninstaller "$PLUGINSDIR\uninstall.exe"
  ${If} ${Errors}
    Abort "Could not extract the new application. The installed version was preserved."
  ${EndIf}
  ClearErrors
  SetOutPath "$INSTDIR"
  ${If} ${Errors}
    Abort "Could not create the installation directory. The installed version was preserved."
  ${EndIf}
  ; Stage on the destination volume. Unique temporary names never overwrite
  ; unknown user files; the previous EXE is retained until all critical writes.
  ClearErrors
  GetTempFileName $NewExe "$INSTDIR"
  GetTempFileName $NewUninstaller "$INSTDIR"
  CopyFiles /SILENT "$PLUGINSDIR\messenger-desktop.exe" "$NewExe"
  CopyFiles /SILENT "$PLUGINSDIR\uninstall.exe" "$NewUninstaller"
  ${If} ${Errors}
    Goto stage_failed
  ${EndIf}
  StrCpy $BackupExe ""
  StrCpy $BackupUninstaller ""
  StrCpy $InstalledUninstaller 0
  ${If} ${FileExists} "$INSTDIR\messenger-desktop.exe"
    GetTempFileName $BackupExe "$INSTDIR"
    Delete "$BackupExe"
    Rename "$INSTDIR\messenger-desktop.exe" "$BackupExe"
    ${If} ${Errors}
      Goto stage_failed
    ${EndIf}
  ${EndIf}
  Rename "$NewExe" "$INSTDIR\messenger-desktop.exe"
  ${If} ${Errors}
    Goto rollback
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\uninstall.exe"
    GetTempFileName $1 "$INSTDIR"
    Delete "$1"
    Rename "$INSTDIR\uninstall.exe" "$1"
    ${If} ${Errors}
      Goto rollback
    ${EndIf}
    StrCpy $BackupUninstaller $1
  ${EndIf}
  Rename "$NewUninstaller" "$INSTDIR\uninstall.exe"
  ${If} ${Errors}
    Goto rollback
  ${EndIf}
  StrCpy $InstalledUninstaller 1
  CreateShortcut "$SMPROGRAMS\Messenger.lnk" "$INSTDIR\messenger-desktop.exe"
  CreateShortcut "$DESKTOP\Messenger.lnk" "$INSTDIR\messenger-desktop.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Messenger"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${KEY}" "Publisher" "fabia"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" '$\"$INSTDIR\messenger-desktop.exe$\"'
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "MainBinaryName" "messenger-desktop.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '$\"$INSTDIR\uninstall.exe$\"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '$\"$INSTDIR\uninstall.exe$\" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  ${If} ${Errors}
    Goto rollback
  ${EndIf}
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" $0
  ${If} ${Errors}
    Goto rollback
  ${EndIf}
  ; Commit: only now can the previous known executable be removed.
  Delete "$NewUninstaller"
  ${If} $BackupExe != ""
    Delete "$BackupExe"
  ${EndIf}
  ${If} $BackupUninstaller != ""
    Delete "$BackupUninstaller"
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\messenger-desktop-tauri.exe"
    ClearErrors
    Delete "$INSTDIR\messenger-desktop-tauri.exe"
    ${If} ${Errors}
      MessageBox MB_ICONEXCLAMATION "Messenger was installed, but the old program file could not be removed. Close it and retry installation. User data was preserved."
    ${EndIf}
  ${EndIf}
  Goto done
rollback:
  ClearErrors
  ${If} $InstalledUninstaller == 1
    Delete "$INSTDIR\uninstall.exe"
  ${EndIf}
  ${If} $BackupUninstaller != ""
    Rename "$BackupUninstaller" "$INSTDIR\uninstall.exe"
    ${If} ${Errors}
      MessageBox MB_ICONSTOP "Could not restore the previous uninstaller, preserved at $BackupUninstaller. Rerun setup to repair uninstall metadata."
    ${EndIf}
  ${EndIf}
  ClearErrors
  Delete "$INSTDIR\messenger-desktop.exe"
  ${If} $BackupExe != ""
    Rename "$BackupExe" "$INSTDIR\messenger-desktop.exe"
    ${If} ${Errors}
      MessageBox MB_ICONSTOP "Installation failed and automatic restore failed. Your previous executable is preserved at $BackupExe. Close Messenger and restore that file before retrying."
      Abort
    ${EndIf}
  ${EndIf}
stage_failed:
  Delete "$NewExe"
  Delete "$NewUninstaller"
  MessageBox MB_ICONSTOP "Installation failed. The previous application was preserved. Check free space and permissions, close Messenger, and retry. Shortcuts or uninstall metadata may need repair by rerunning setup."
  Abort
done:
SectionEnd

Section "Uninstall"
  ${If} ${FileExists} "$INSTDIR\messenger-desktop.exe"
    ClearErrors
    Delete "$INSTDIR\messenger-desktop.exe"
    ${If} ${Errors}
      Abort "Could not remove Messenger. Close the application and retry."
    ${EndIf}
  ${EndIf}
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Messenger.lnk"
  Delete "$DESKTOP\Messenger.lnk"
  DeleteRegKey HKCU "${KEY}"
  ; Never delete APP_ID data, EBWebView, cookies, logs or encryption storage.
SectionEnd

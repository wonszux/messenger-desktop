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
; Test builds use separate registry/shortcut names, never the real installation.
!ifdef TEST_NAMESPACE
  !define KEY_PARENT "Software\MessengerInstallerTests\${TEST_NAMESPACE}"
  !define LINK_NAME "MessengerTest-${TEST_NAMESPACE}"
!else
  !define KEY_PARENT "Software\Microsoft\Windows\CurrentVersion\Uninstall"
  !define LINK_NAME "Messenger"
  !ifdef TEST_FAIL_AT
    !error "Fault injection requires TEST_NAMESPACE"
  !endif
!endif
!define KEY "${KEY_PARENT}\Messenger"
!define WVKEY "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
; ICoreWebView2_18 was released with SDK 1.0.1823.32 / Runtime 114.
!define MIN_WEBVIEW "114.0.0.0"
Var NewExe
Var BackupExe
Var NewUninstaller
Var BackupUninstaller
Var InstalledUninstaller
Var SetupMutex
Var RegistryRoot
Var StageName
Var StageKey
Var BackupName
Var RegistryBackedUp
Var RegistryInstalled
Var BackupStart
Var BackupDesktop
Var ShortcutsChanged
Var RollbackFailed

!macro FailAt POINT LABEL
  !ifdef TEST_FAIL_AT
    !if "${TEST_FAIL_AT}" == "${POINT}"
      Goto ${LABEL}
    !endif
  !endif
!macroend

!macro BackupShortcut PATH BACKUP
  ${If} ${FileExists} "${PATH}"
    GetTempFileName ${BACKUP} "$INSTDIR"
    ${If} ${Errors}
      Goto stage_failed
    ${EndIf}
    CopyFiles /SILENT "${PATH}" "${BACKUP}"
    ${If} ${Errors}
      Goto stage_failed
    ${EndIf}
  ${EndIf}
!macroend

!macro RestoreShortcut PATH BACKUP
  ClearErrors
  ${If} ${BACKUP} != ""
    CopyFiles /SILENT "${BACKUP}" "${PATH}"
  ${ElseIf} ${FileExists} "${PATH}"
    Delete "${PATH}"
  ${EndIf}
  ${If} ${Errors}
    StrCpy $RollbackFailed 1
  ${EndIf}
!macroend

!macro AcquireSetupLock
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\${LINK_NAME}-Setup")p.s'
  Pop $SetupMutex
  System::Call 'kernel32::GetLastError()i.r0'
  ${If} $SetupMutex == 0
  ${OrIf} $0 == 183
    Abort "Another Messenger setup is running, or its lock is unavailable."
  ${EndIf}
!macroend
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
      MessageBox MB_ICONSTOP "Close Messenger before installing or uninstalling." /SD IDOK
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
  ; Keep concurrent setup processes from sharing a destination/registry switch.
  !insertmacro AcquireSetupLock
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
  !insertmacro AcquireSetupLock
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
  Call CheckProcesses
  ClearErrors
  GetTempFileName $NewExe "$INSTDIR"
  ${If} ${Errors}
    Goto stage_failed
  ${EndIf}
  GetTempFileName $NewUninstaller "$INSTDIR"
  ${If} ${Errors}
    Goto stage_failed
  ${EndIf}
  CopyFiles /SILENT "$PLUGINSDIR\messenger-desktop.exe" "$NewExe"
  CopyFiles /SILENT "$PLUGINSDIR\uninstall.exe" "$NewUninstaller"
  ${If} ${Errors}
    Goto stage_failed
  ${EndIf}
  !insertmacro FailAt "stage" stage_failed
  ; Stage complete metadata before replacing any installed file. Rename keys
  ; through an explicit 64-bit parent handle; the old subtree is the rollback.
  System::Call 'advapi32::RegCreateKeyExW(p 0x80000001, w "${KEY_PARENT}", i 0, p 0, i 0, i 0xF013F, p 0, *p .r0, p 0)i.r1'
  StrCpy $RegistryRoot $0
  ${If} $1 != 0
    Goto stage_failed
  ${EndIf}
  ${GetFileName} "$PLUGINSDIR" $0
  StrCpy $StageName "Messenger-stage-$0"
  StrCpy $BackupName "Messenger-backup-$0"
  StrCpy $StageKey "${KEY_PARENT}\$StageName"
  ClearErrors
  CreateShortcut "$PLUGINSDIR\Messenger.lnk" "$INSTDIR\messenger-desktop.exe"
  !insertmacro BackupShortcut "$SMPROGRAMS\${LINK_NAME}.lnk" $BackupStart
  !insertmacro BackupShortcut "$DESKTOP\${LINK_NAME}.lnk" $BackupDesktop
  WriteRegStr HKCU "$StageKey" "DisplayName" "Messenger"
  WriteRegStr HKCU "$StageKey" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "$StageKey" "Publisher" "fabia"
  WriteRegStr HKCU "$StageKey" "DisplayIcon" '$\"$INSTDIR\messenger-desktop.exe$\"'
  WriteRegStr HKCU "$StageKey" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "$StageKey" "MainBinaryName" "messenger-desktop.exe"
  !ifdef TEST_FAIL_AT
    !if "${TEST_FAIL_AT}" == "registry-write"
      ; Simulate a failed write followed by successful writes: GetSize must
      ; never clear that error and allow a partially staged key to commit.
      DeleteRegValue HKCU "$StageKey" "MainBinaryName"
      SetErrors
    !endif
  !endif
  WriteRegStr HKCU "$StageKey" "UninstallString" '$\"$INSTDIR\uninstall.exe$\"'
  WriteRegStr HKCU "$StageKey" "QuietUninstallString" '$\"$INSTDIR\uninstall.exe$\" /S'
  WriteRegDWORD HKCU "$StageKey" "NoModify" 1
  WriteRegDWORD HKCU "$StageKey" "NoRepair" 1
  ${If} ${Errors}
    Goto stage_failed
  ${EndIf}
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  ${If} ${Errors}
    Goto stage_failed
  ${EndIf}
  WriteRegDWORD HKCU "$StageKey" "EstimatedSize" $0
  ${If} ${Errors}
    Goto stage_failed
  ${EndIf}
  !insertmacro FailAt "registry-stage" stage_failed
  StrCpy $BackupExe ""
  StrCpy $BackupUninstaller ""
  StrCpy $InstalledUninstaller 0
  ${If} ${FileExists} "$INSTDIR\messenger-desktop.exe"
    GetTempFileName $BackupExe "$INSTDIR"
    ${If} ${Errors}
      Goto stage_failed
    ${EndIf}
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
  !insertmacro FailAt "exe" rollback
  ${If} ${FileExists} "$INSTDIR\uninstall.exe"
    GetTempFileName $1 "$INSTDIR"
    ${If} ${Errors}
      Goto rollback
    ${EndIf}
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
  !insertmacro FailAt "uninstaller" rollback
  System::Call 'advapi32::RegRenameKey(p $RegistryRoot, w "Messenger", w "$BackupName")i.r0'
  ${If} $0 == 0
    StrCpy $RegistryBackedUp 1
  ${ElseIf} $0 != 2
    Goto rollback
  ${EndIf}
  !insertmacro FailAt "registry-backup" rollback
  System::Call 'advapi32::RegRenameKey(p $RegistryRoot, w "$StageName", w "Messenger")i.r0'
  ${If} $0 != 0
    Goto rollback
  ${EndIf}
  StrCpy $RegistryInstalled 1
  !insertmacro FailAt "registry" rollback
  StrCpy $ShortcutsChanged 1
  ClearErrors
  CopyFiles /SILENT "$PLUGINSDIR\Messenger.lnk" "$SMPROGRAMS\${LINK_NAME}.lnk"
  ${If} ${Errors}
    Goto rollback
  ${EndIf}
  !insertmacro FailAt "shortcut" rollback
  CopyFiles /SILENT "$PLUGINSDIR\Messenger.lnk" "$DESKTOP\${LINK_NAME}.lnk"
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
  Delete "$BackupStart"
  Delete "$BackupDesktop"
  DeleteRegKey HKCU "${KEY_PARENT}\$BackupName"
  ${If} ${FileExists} "$INSTDIR\messenger-desktop-tauri.exe"
    ClearErrors
    Delete "$INSTDIR\messenger-desktop-tauri.exe"
    ${If} ${Errors}
      MessageBox MB_ICONEXCLAMATION "Messenger was installed, but the old program file could not be removed. Close it and retry installation. User data was preserved."
    ${EndIf}
  ${EndIf}
  Goto done
rollback:
  ${If} $ShortcutsChanged == 1
    !insertmacro RestoreShortcut "$SMPROGRAMS\${LINK_NAME}.lnk" $BackupStart
    !insertmacro RestoreShortcut "$DESKTOP\${LINK_NAME}.lnk" $BackupDesktop
  ${EndIf}
  ${If} $RegistryInstalled == 1
    ClearErrors
    DeleteRegKey HKCU "${KEY}"
    ${If} ${Errors}
      StrCpy $RollbackFailed 1
    ${EndIf}
  ${EndIf}
  ${If} $RegistryBackedUp == 1
    System::Call 'advapi32::RegRenameKey(p $RegistryRoot, w "$BackupName", w "Messenger")i.r0'
    ${If} $0 != 0
      StrCpy $RollbackFailed 1
    ${EndIf}
  ${EndIf}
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
  ${If} $StageKey != ""
    DeleteRegKey HKCU "$StageKey"
  ${EndIf}
  ${If} $RollbackFailed == 1
    MessageBox MB_ICONSTOP "Installation failed and metadata could not be fully restored. Backups remain in $INSTDIR and HKCU\${KEY_PARENT}\$BackupName. Close Messenger and rerun setup to repair. User data was preserved." /SD IDOK
  ${Else}
    Delete "$BackupStart"
    Delete "$BackupDesktop"
    MessageBox MB_ICONSTOP "Installation failed. The previous application was preserved. Check free space and permissions, close Messenger, and retry. User data was preserved." /SD IDOK
  ${EndIf}
  System::Call 'advapi32::RegCloseKey(p $RegistryRoot)'
  SetErrorLevel 1
  Abort
done:
  System::Call 'advapi32::RegCloseKey(p $RegistryRoot)'
SectionEnd

Section "Uninstall"
  ${If} ${FileExists} "$INSTDIR\messenger-desktop.exe"
    ClearErrors
    Delete "$INSTDIR\messenger-desktop.exe"
    ${If} ${Errors}
      Abort "Could not remove Messenger. Close the application and retry."
    ${EndIf}
  ${EndIf}
  ; Keep the uninstaller available for retry until metadata cleanup succeeds.
  ClearErrors
  ${If} ${FileExists} "$SMPROGRAMS\${LINK_NAME}.lnk"
    Delete "$SMPROGRAMS\${LINK_NAME}.lnk"
  ${EndIf}
  ${If} ${FileExists} "$DESKTOP\${LINK_NAME}.lnk"
    Delete "$DESKTOP\${LINK_NAME}.lnk"
  ${EndIf}
  ${If} ${Errors}
    Abort "Could not remove Messenger shortcuts. Check permissions and rerun uninstall."
  ${EndIf}
  ReadRegStr $0 HKCU "${KEY}" "UninstallString"
  ${If} $0 != ""
    ClearErrors
    DeleteRegKey HKCU "${KEY}"
    ${If} ${Errors}
      Abort "Could not remove Messenger uninstall metadata. Check permissions and retry."
    ${EndIf}
  ${EndIf}
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  ; Never delete APP_ID data, EBWebView, cookies, logs or encryption storage.
SectionEnd

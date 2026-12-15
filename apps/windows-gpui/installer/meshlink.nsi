; meshlink Windows installer (NSIS)
; Build from apps/windows-gpui after `cargo build --release`:
;   makensis installer\meshlink.nsi
Unicode true
RequestExecutionLevel user

!define APP_NAME "meshlink"
!define APP_VERSION "0.1.0"
!define APP_EXE "meshlink.exe"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "meshlink_${APP_VERSION}_x64-setup.exe"
InstallDir "$LOCALAPPDATA\meshlink"
InstallDirRegKey HKCU "Software\meshlink" "InstallDir"

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "meshlink" SecMain
  SetOutPath "$INSTDIR"
  File "..\target\release\meshlink.exe"
  File "..\target\release\meshlinkd.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\meshlink" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\meshlink" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\meshlink" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\meshlink" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\meshlink" "InstallLocation" "$INSTDIR"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\meshlink" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\meshlink" "NoRepair" 1
SectionEnd

Section "Uninstall"
  ; Stop running processes and remove login launch.
  nsExec::ExecToLog 'taskkill /IM meshlink.exe /F'
  nsExec::ExecToLog 'taskkill /IM meshlinkd.exe /F'
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "meshlink"
  DeleteRegKey HKCU "Software\meshlink"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\meshlink"
  Delete "$INSTDIR\meshlink.exe"
  Delete "$INSTDIR\meshlinkd.exe"
  Delete "$INSTDIR\tray-icon.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  ; Data is optional: keep paired devices and layout unless the user says yes.
  IfSilent keep_data
  MessageBox MB_YESNO|MB_ICONQUESTION "Remove meshlink app data (paired devices, layout, and logs)?" IDNO keep_data
  RMDir /r "$APPDATA\meshlink"
  RMDir /r "$LOCALAPPDATA\com.meshlink.meshlink"
keep_data:
SectionEnd

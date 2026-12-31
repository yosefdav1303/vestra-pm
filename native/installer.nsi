; Vestra installer for the Rune app. Per-user, no admin rights. It opens the workspace
; the Tauri app used and takes over the Vestra shortcuts; an installed Tauri build is
; left in place for the user to remove.
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef BINARY
  !define BINARY "target\release\vestra-native.exe"
!endif
!ifndef OUTFILE
  !define OUTFILE "Vestra_${VERSION}_x64-setup.exe"
!endif

!define APP "Vestra"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\VestraRune"

Name "${APP}"
OutFile "${OUTFILE}"
Unicode True
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Vestra Rune"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Vestra.exe"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Private RC metadata: numeric PE fields and exact textual SemVer.
!if "${VERSION}" == "0.12.0-rc.1"
  VIProductVersion "0.12.0.1"
  VIFileVersion "0.12.0.1"
  VIAddVersionKey /LANG=1033 "ProductName" "Vestra"
  VIAddVersionKey /LANG=1033 "FileDescription" "Vestra release candidate installer"
  VIAddVersionKey /LANG=1033 "CompanyName" "Vestra"
  VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
  VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"
  VIAddVersionKey /LANG=1033 "LegalCopyright" "Vestra"
!endif

Var Reopen

; "/P" installs without the pages and "/R" opens Vestra afterwards: what the app passes
; when it updates itself.
Function .onInit
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/P" $R1
  ${IfNot} ${Errors}
    SetSilent silent
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/R" $R1
  ${IfNot} ${Errors}
    StrCpy $Reopen 1
  ${EndIf}
FunctionEnd

!macro CloseRunningVestra
  StrCpy $R4 "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
  ${IfNot} ${FileExists} $R4
    StrCpy $R4 "$SYSDIR\WindowsPowerShell\v1.0\powershell.exe"
  ${EndIf}
  ; The old Tauri install keeps the same process name and startup entry. Close every copy
  ; before migration, not only the copy in this install folder, so both versions cannot run.
  nsExec::ExecToLog `"$R4" -NoProfile -NonInteractive -WindowStyle Hidden -Command "$$running = Get-Process -Name Vestra -ErrorAction SilentlyContinue; $$running | ForEach-Object { $$_.CloseMainWindow() | Out-Null }; Start-Sleep -Milliseconds 1500; Get-Process -Name Vestra -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue"`
  Pop $R3
  ${If} ${FileExists} "$INSTDIR\Vestra.exe"
    StrCpy $R2 0
    ${Do}
      Sleep 250
      ClearErrors
      Delete "$INSTDIR\Vestra.exe"
      ${IfNot} ${Errors}
        ${ExitDo}
      ${EndIf}
      IntOp $R2 $R2 + 1
    ${LoopUntil} $R2 >= 20
  ${EndIf}
!macroend

Section "Install"
  SetOutPath "$INSTDIR"
  ; Close any running Vestra instance (main window or Notch) before replacing the binary.
  !insertmacro CloseRunningVestra
  IfFileExists "$INSTDIR\Vestra.exe" 0 install_files
    MessageBox MB_OK|MB_ICONEXCLAMATION "Close Vestra, then run the installer again." /SD IDOK
    SetErrorLevel 1
    Abort
  install_files:
  File "/oname=Vestra.exe" "${BINARY}"
  File "assets\OFL-DMSans.txt"
  File "assets\OFL-Manrope.txt"
  !ifdef WHATSAPP_BUNDLE
    SetOutPath "$INSTDIR\whatsapp-sidecar"
    File /r "${WHATSAPP_BUNDLE}\*.*"
    SetOutPath "$INSTDIR"
  !endif

  File "assets\LICENSE-qrcode-MIT.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\Vestra.exe"
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\Vestra.exe"
  ; Ask the shell to reload icons, so a pinned or existing shortcut picks up a changed app icon.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Vestra"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\Vestra.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ; Preserve an existing Start with Windows choice, but move it from the old Tauri binary
  ; to this Rune binary. A missing value means the user turned autostart off, so keep it off.
  ReadRegStr $R5 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Vestra"
  ${If} $R5 != ""
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Vestra" '"$INSTDIR\Vestra.exe" --autostart'
  ${EndIf}
  ${If} $Reopen == 1
    Exec '"$INSTDIR\Vestra.exe"'
  ${EndIf}
SectionEnd

; The workspace lives in %APPDATA% and is never removed.
Section "Uninstall"
  !insertmacro CloseRunningVestra
  IfFileExists "$INSTDIR\Vestra.exe" 0 removed
    MessageBox MB_OK|MB_ICONEXCLAMATION "Close Vestra, then run the uninstaller again." /SD IDOK
    SetErrorLevel 1
    Abort
  removed:
  Delete "$INSTDIR\OFL-DMSans.txt"
  Delete "$INSTDIR\OFL-Manrope.txt"
  Delete "$INSTDIR\LICENSE-qrcode-MIT.txt"
  Delete "$INSTDIR\uninstall.exe"
  ; Only the reserved installer-managed bundle; local encrypted session lives in the workspace.
  !ifdef WHATSAPP_BUNDLE
    RMDir /r "$INSTDIR\whatsapp-sidecar"
  !endif
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  ; The sign-in task that Start with Windows registered, and the note that it exists.
  ReadEnvStr $R5 USERNAME
  nsExec::Exec 'schtasks /delete /tn "Vestra at sign-in ($R5)" /f'
  Pop $R6
  Delete "$APPDATA\com.vestra.productivity\autostart-task"
  Delete "$DESKTOP\${APP}.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd

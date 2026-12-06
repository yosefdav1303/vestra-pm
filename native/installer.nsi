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

Section "Install"
  SetOutPath "$INSTDIR"
  ; The app that started the update is still closing: wait for it to let go of the file.
  StrCpy $R2 0
  ${Do}
    ClearErrors
    Delete "$INSTDIR\Vestra.exe"
    ${IfNot} ${Errors}
      ${ExitDo}
    ${EndIf}
    IntOp $R2 $R2 + 1
    Sleep 500
  ${LoopUntil} $R2 >= 40
  File "/oname=Vestra.exe" "${BINARY}"
  File "assets\OFL-DMSans.txt"
  File "assets\OFL-Manrope.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\Vestra.exe"
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\Vestra.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Vestra"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\Vestra.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${If} $Reopen == 1
    Exec '"$INSTDIR\Vestra.exe"'
  ${EndIf}
SectionEnd

; The workspace lives in %APPDATA% and is never removed.
Section "Uninstall"
  ClearErrors
  Delete "$INSTDIR\Vestra.exe"
  IfErrors 0 removed
    MessageBox MB_OK|MB_ICONEXCLAMATION "Close Vestra, then run the uninstaller again." /SD IDOK
    SetErrorLevel 1
    Abort
  removed:
  Delete "$INSTDIR\OFL-DMSans.txt"
  Delete "$INSTDIR\OFL-Manrope.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd

; The Windows installer: for this user only, so Windows asks for no administrator. Run by make_windows.sh.
Unicode true
!include MUI2.nsh
!include x64.nsh
Name "ScriptAI"
OutFile "..\dist\ScriptAI-Setup-${VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\ScriptAI"
RequestExecutionLevel user
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "ScriptAI"
VIAddVersionKey "FileDescription" "ScriptAI Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" ""
!define MUI_ICON "brand\ScriptAI.ico"
!define MUI_UNICON "brand\ScriptAI.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\ScriptAI.exe"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!define GONE "Software\Microsoft\Windows\CurrentVersion\Uninstall\ScriptAI"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "ScriptAI needs 64-bit Windows 10 or 11." /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  ; a running ScriptAI keeps its file: ask, never kill, since it may hold unsaved work
  again:
  ClearErrors
  SetOverwrite try
  File "..\dist\app\ScriptAI.exe"
  SetOverwrite on
  IfErrors 0 written
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "ScriptAI is open. Close it, then press Retry." /SD IDCANCEL IDRETRY again
    Abort
  written:
  ; all of it anew: a file of an older version must not stay beside the new ones
  RMDir /r "$INSTDIR\adzim"
  SetOutPath "$INSTDIR\adzim"
  File /r "..\dist\app\adzim\*.*"
  SetOutPath "$INSTDIR\tools"
  File "..\dist\app\tools\uv.exe"
  SetOutPath "$INSTDIR"
  File /oname=NOTICE.txt "..\NOTICE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\ScriptAI.lnk" "$INSTDIR\ScriptAI.exe"
  CreateShortcut "$DESKTOP\ScriptAI.lnk" "$INSTDIR\ScriptAI.exe"
  WriteRegStr HKCU "Software\Classes\.scriptai" "" "ScriptAI.Script"
  WriteRegStr HKCU "Software\Classes\ScriptAI.Script" "" "ScriptAI Script"
  WriteRegStr HKCU "Software\Classes\ScriptAI.Script\DefaultIcon" "" "$INSTDIR\ScriptAI.exe,0"
  WriteRegStr HKCU "Software\Classes\ScriptAI.Script\shell\open\command" "" '"$INSTDIR\ScriptAI.exe" "%1"'
  ; offered, not taken: Final Draft and Fountain files keep the app they have
  WriteRegStr HKCU "Software\Classes\.fdx\OpenWithProgids" "ScriptAI.Script" ""
  WriteRegStr HKCU "Software\Classes\.fountain\OpenWithProgids" "ScriptAI.Script" ""
  WriteRegStr HKCU "${GONE}" "DisplayName" "ScriptAI"
  WriteRegStr HKCU "${GONE}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${GONE}" "DisplayIcon" "$INSTDIR\ScriptAI.exe"
  WriteRegStr HKCU "${GONE}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${GONE}" "NoModify" 1
  WriteRegDWORD HKCU "${GONE}" "NoRepair" 1
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

; The scripts, the settings and the backups stay.
Section Uninstall
  gone:
  ClearErrors
  Delete "$INSTDIR\ScriptAI.exe"
  IfErrors 0 free
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "ScriptAI is open. Close it, then press Retry." /SD IDCANCEL IDRETRY gone
    Abort
  free:
  Delete "$INSTDIR\NOTICE.txt"
  Delete "$INSTDIR\tools\uv.exe"
  RMDir "$INSTDIR\tools"
  RMDir /r "$INSTDIR\adzim"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\ScriptAI.lnk"
  Delete "$DESKTOP\ScriptAI.lnk"
  DeleteRegValue HKCU "Software\Classes\.fdx\OpenWithProgids" "ScriptAI.Script"
  DeleteRegValue HKCU "Software\Classes\.fountain\OpenWithProgids" "ScriptAI.Script"
  DeleteRegKey HKCU "Software\Classes\.scriptai"
  DeleteRegKey HKCU "Software\Classes\ScriptAI.Script"
  DeleteRegKey HKCU "${GONE}"
SectionEnd

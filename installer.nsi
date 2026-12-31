; Builds the installer of Chuckhole Grab: ./build.sh. For the current user only, so Windows doesn't ask for an administrator.
Unicode true
!include MUI2.nsh
!include FileFunc.nsh
!define ID "ChuckholeGrab"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
Name "Chuckhole Grab" "Chuckhole Grab"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${ID}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
BrandingText "Chuckhole Grab ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "Chuckhole Grab"
VIAddVersionKey FileDescription "Chuckhole Grab Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey CompanyName "AppWeb Labs"
VIAddVersionKey LegalCopyright "AppWeb Labs"
!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"
!define MUI_FINISHPAGE_TITLE "It’s ready"
!define MUI_FINISHPAGE_TEXT "Play a video in your browser, and a little monster offers to get it as an MP4 or an MP3. Then it waits in the corner of the screen; click it to be asked again. It starts with Windows, and its icon beside the clock can switch that off. The first time it gets a small helper, about 24 MB."
!define MUI_FINISHPAGE_RUN "$INSTDIR\ChuckholeGrab.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start it now"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
; The app updates itself with /S /R: quietly, and then it's started again, also if something went wrong.
Var AGAIN
Function .onInit
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/R" $1
  IfErrors +2
    StrCpy $AGAIN "1"
FunctionEnd
!macro BACK
  StrCmp $AGAIN "1" 0 +2
    Exec '"$INSTDIR\ChuckholeGrab.exe" --again'
!macroend
Function .onInstSuccess
  !insertmacro BACK
FunctionEnd
Function .onInstFailed
  !insertmacro BACK
FunctionEnd

!macro CLOSE un
Function ${un}CloseApp
  IfFileExists "$INSTDIR\ChuckholeGrab.exe" 0 done
  ExecWait '"$INSTDIR\ChuckholeGrab.exe" --quit'
  StrCpy $1 0
  again:
    ClearErrors
    FileOpen $0 "$INSTDIR\ChuckholeGrab.exe" a
    IfErrors 0 free
    IntOp $1 $1 + 1
    Sleep 200
    IntCmp $1 25 stuck again stuck
  stuck:
    MessageBox MB_OK|MB_ICONEXCLAMATION "Chuckhole Grab is still open. Click its monster beside the clock, choose Close, and try again." /SD IDOK
    Abort
  free:
    FileClose $0
  done:
FunctionEnd
!macroend
!insertmacro CLOSE ""
!insertmacro CLOSE "un."
Section
  Call CloseApp
  SetOutPath "$INSTDIR"
  File "${BIN}\ChuckholeGrab.exe"
  File "THIRD-PARTY.txt"
  CreateShortcut "$SMPROGRAMS\Chuckhole Grab.lnk" "$INSTDIR\ChuckholeGrab.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "Chuckhole Grab"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\ChuckholeGrab.exe"
  WriteRegStr HKCU "${UNINST}" "Publisher" "AppWeb Labs"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINST}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  ; Starts with Windows, unless you've switched that off since: then a new version leaves it off.
  ReadRegStr $0 HKCU "${UNINST}" "StartSet"
  StrCmp $0 "1" startset
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ChuckholeGrab" '"$INSTDIR\ChuckholeGrab.exe"'
    WriteRegStr HKCU "${UNINST}" "StartSet" "1"
  startset:
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" $0
SectionEnd
Section Uninstall
  Call un.CloseApp
  Delete "$INSTDIR\ChuckholeGrab.exe"
  Delete "$INSTDIR\THIRD-PARTY.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Chuckhole Grab.lnk"
  Delete "$LOCALAPPDATA\ChuckholeGrab\settings.txt"
  Delete "$LOCALAPPDATA\ChuckholeGrab\log.txt"
  Delete "$LOCALAPPDATA\ChuckholeGrab\closed.txt"
  Delete "$LOCALAPPDATA\ChuckholeGrab\update.txt"
  Delete "$LOCALAPPDATA\ChuckholeGrab\tool.sum"
  Delete "$LOCALAPPDATA\ChuckholeGrab\qjs.exe"
  Delete "$LOCALAPPDATA\ChuckholeGrab\qjs.part"
  RMDir /r "$LOCALAPPDATA\ChuckholeGrab\update"
  RMDir /r "$LOCALAPPDATA\ChuckholeGrab\tool"
  RMDir /r "$LOCALAPPDATA\ChuckholeGrab\tool.new"
  RMDir /r "$LOCALAPPDATA\ChuckholeGrab\cache"
  RMDir /r "$LOCALAPPDATA\ChuckholeGrab\part"
  RMDir "$LOCALAPPDATA\ChuckholeGrab"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ChuckholeGrab"
  DeleteRegKey HKCU "${UNINST}"
SectionEnd

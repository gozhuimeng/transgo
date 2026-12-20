; transgo Windows NSIS installer (per-user install under %LOCALAPPDATA%\Programs\transgo, no admin required).
; Build-time defines: APP_VERSION, APP_VARIANT, VARIANT_LABEL, SOURCE_DIR, OUTFILE

Unicode true
!include "MUI2.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "0.1.1"
!endif
!ifndef APP_VARIANT
  !define APP_VARIANT "standard"
!endif
!ifndef VARIANT_LABEL
  !define VARIANT_LABEL "Standard"
!endif
!ifndef SOURCE_DIR
  !define SOURCE_DIR "dist\stage"
!endif
!ifndef OUTFILE
  !define OUTFILE "transgo-setup.exe"
!endif
!ifndef ICON_FILE
  !define ICON_FILE "crates\transgo-gui\assets\transgo.ico"
!endif

Name "transgo v${APP_VERSION} (${VARIANT_LABEL})"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\transgo"
InstallDirRegKey HKCU "Software\transgo" "InstallDir"
RequestExecutionLevel user
BrandingText "transgo"
ShowInstDetails show
ShowUninstDetails show

!define MUI_ABORTWARNING
!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\transgo-gui.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch transgo"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
  ; Show the language chooser; NSIS preselects the system language when available.
  !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd

Section "transgo" SecMain
  SetOutPath "$INSTDIR"
  File "${SOURCE_DIR}\transgo.exe"
  File "${SOURCE_DIR}\transgo-gui.exe"
  File "${SOURCE_DIR}\README.txt"
!if "${APP_VARIANT}" == "embedded-font"
  File "${SOURCE_DIR}\OFL.txt"
!endif
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateDirectory "$SMPROGRAMS\transgo"
  CreateShortcut "$SMPROGRAMS\transgo\transgo.lnk" "$INSTDIR\transgo-gui.exe"
  CreateShortcut "$SMPROGRAMS\transgo\Uninstall transgo.lnk" "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "Software\transgo" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\transgo" "Variant" "${APP_VARIANT}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\transgo" "DisplayName" "transgo"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\transgo" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\transgo" "Publisher" "transgo"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\transgo" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\transgo" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\transgo" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\transgo" "NoRepair" 1
SectionEnd

Section "Uninstall"
  ; Remove HKCU Run autostart value and installed files
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "transgo"
  Delete "$INSTDIR\transgo.exe"
  Delete "$INSTDIR\transgo-gui.exe"
  Delete "$INSTDIR\README.txt"
!if "${APP_VARIANT}" == "embedded-font"
  Delete "$INSTDIR\OFL.txt"
!endif
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\transgo\transgo.lnk"
  Delete "$SMPROGRAMS\transgo\Uninstall transgo.lnk"
  RMDir "$SMPROGRAMS\transgo"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\transgo"
  DeleteRegKey HKCU "Software\transgo"
SectionEnd

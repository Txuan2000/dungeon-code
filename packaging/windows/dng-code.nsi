; dng-code NSIS installer script
; Script for Windows packaging

!include "MUI2.nsh"

Name "dng-code"
OutFile "packaging/windows/output/dng-code-setup-1.0.0-beta.exe"
InstallDir "$PROGRAMFILES\dng-code"
RequestExecutionLevel admin

!define MUI_ABORTWARNING
!define MUI_ICON "packaging\windows\dng-code.ico"
!define MUI_UNICON "packaging\windows\dng-code.ico"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_WELCOME
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
!insertmacro MUI_DESCRIPTION_TEXT ${INSTDIR} "dng-code - Lightweight code editor"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "dng-code" SEC01
  SetOutPath "$INSTDIR"
  File "target\release\dng-code.exe"
  File "LICENSE"
  File "README.md"
  
  CreateShortCut "$DESKTOP\dng-code.lnk" "$INSTDIR\dng-code.exe"
  CreateShortCut "$SMPROGRAMS\dng-code.lnk" "$INSTDIR\dng-code.exe"
  
  WriteUninstaller "$INSTDIR\uninstall.exe"
  
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\dng-code" "DisplayName" "dng-code"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\dng-code" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\dng-code" "DisplayIcon" '"$INSTDIR\dng-code.exe"'
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\dng-code" "Publisher" "Txuan2000"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\dng-code" "URLInfoAbout" "https://github.com/Txuan2000/dungeon-code"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\dng-code.exe"
  Delete "$INSTDIR\uninstall.exe"
  Delete "$DESKTOP\dng-code.lnk"
  Delete "$SMPROGRAMS\dng-code.lnk"
  
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\dng-code"
SectionEnd
; Windows setup program. Installs for the current user, without administrator rights.
; Built by windows.sh.
Unicode true
!include MUI2.nsh
!include x64.nsh

!define NAME "Bear PDF"
!define CLASSES "Software\Classes"
!define PROGID "BearPDF.Document"
!define CAPABILITIES "Software\BearPDF\Capabilities"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\BearPDF"

Name "${NAME}"
OutFile "${OUTPUT}"
!uninstfinalize 'bash "${SIGN}" "%1"' = 0
RequestExecutionLevel user
; Fixed, so that uninstalling can never remove files from a folder with other things in it.
InstallDir "$LOCALAPPDATA\Programs\Bear PDF"
SetCompressor /SOLID lzma
ManifestDPIAware true
BrandingText "${NAME} ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${NAME}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey FileDescription "${NAME} Setup"
VIAddVersionKey LegalCopyright "${NAME}"

!define MUI_ICON "bear-pdf.ico"
!define MUI_UNICON "bear-pdf.ico"
!define MUI_WELCOMEPAGE_TITLE "${NAME}"
!define MUI_WELCOMEPAGE_TEXT "This installs ${NAME} ${VERSION} for your account. Close ${NAME} if it is open.$\r$\n$\r$\nChoose Install to continue."
!define MUI_FINISHPAGE_RUN "$INSTDIR\bear-pdf.exe"
!define MUI_FINISHPAGE_LINK "Choose ${NAME} for PDF files"
!define MUI_FINISHPAGE_LINK_LOCATION "ms-settings:defaultapps"
!define MUI_WELCOMEFINISHPAGE_BITMAP "setup.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "setup.bmp"
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE English

; Given by the program when it updates itself. It opens again afterwards.
!include FileFunc.nsh
Var update

; Windows refuses to delete a running program. Stop before changing anything else.
!macro DeleteProgram
  ClearErrors
  Delete "$INSTDIR\bear-pdf.exe"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONEXCLAMATION "Close ${NAME}, then try again." /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
!macroend

Function .onInit
!if ${ARCH} == arm64
  ${IfNot} ${IsNativeARM64}
    MessageBox MB_OK|MB_ICONSTOP "This ${NAME} setup is for ARM computers. Download the x64 one." /SD IDOK
!else
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "${NAME} needs 64-bit Windows." /SD IDOK
!endif
    SetErrorLevel 2
    Quit
  ${EndIf}
  SetRegView 64
  ; Ignore a folder given with /D, for the reason above.
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Bear PDF"
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $update 1
  ${EndIf}
FunctionEnd

Function un.onInit
  SetRegView 64
FunctionEnd

Section "Install"
  ; The program starts this just before it ends, which can take a moment.
  ${If} $update == 1
    StrCpy $1 120
    ${Do}
      ClearErrors
      Delete "$INSTDIR\bear-pdf.exe"
      ${IfNot} ${Errors}
      ${OrIf} $1 == 0
        ${Break}
      ${EndIf}
      IntOp $1 $1 - 1
      Sleep 250
    ${Loop}
  ${EndIf}
  !insertmacro DeleteProgram
  SetOutPath "$INSTDIR"
  File "/oname=bear-pdf.exe" "${BINARY}"
  File "/oname=LICENSE.txt" "..\LICENSE"
  File "/oname=Inter-LICENSE.txt" "..\assets\fonts\Inter-LICENSE.txt"
  File "/oname=JetBrainsMono-OFL.txt" "..\assets\fonts\JetBrainsMono-OFL.txt"
  File "/oname=OCR-MODELS.md" "..\assets\ocr\OCR-MODELS.md"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\bear-pdf.exe"

  ; Offered for PDF files, never put in place of the program the person chose.
  WriteRegStr HKCU "${CLASSES}\${PROGID}" "" "PDF document"
  WriteRegStr HKCU "${CLASSES}\${PROGID}\DefaultIcon" "" '"$INSTDIR\bear-pdf.exe",0'
  WriteRegStr HKCU "${CLASSES}\${PROGID}\shell\open\command" "" '"$INSTDIR\bear-pdf.exe" "%1"'
  WriteRegStr HKCU "${CLASSES}\.pdf\OpenWithProgids" "${PROGID}" ""
  WriteRegStr HKCU "${CAPABILITIES}" "ApplicationName" "${NAME}"
  WriteRegStr HKCU "${CAPABILITIES}" "ApplicationDescription" "View and edit PDF files"
  WriteRegStr HKCU "${CAPABILITIES}\FileAssociations" ".pdf" "${PROGID}"
  WriteRegStr HKCU "Software\RegisteredApplications" "${NAME}" "${CAPABILITIES}"

  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\bear-pdf.exe"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  SectionGetSize 0 $0
  WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" $0
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ${If} $update == 1
    Exec '"$INSTDIR\bear-pdf.exe"'
  ${EndIf}
SectionEnd

; Settings and recovery copies are kept.
Section "Uninstall"
  !insertmacro DeleteProgram
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\Inter-LICENSE.txt"
  Delete "$INSTDIR\JetBrainsMono-OFL.txt"
  Delete "$INSTDIR\OCR-MODELS.md"
  ; Interactive and /S uninstalls run from a temporary copy. Windows on ARM
  ; can keep the original launcher locked briefly after it has exited.
  ${If} $EXEDIR != $INSTDIR
    StrCpy $1 120
    retryLauncher:
      Delete "$INSTDIR\uninstall.exe"
      IfFileExists "$INSTDIR\uninstall.exe" 0 launcherRemoved
      IntOp $1 $1 - 1
      IntCmp $1 0 launcherBusy
      Sleep 250
      Goto retryLauncher
    launcherBusy:
      SetErrorLevel 2
    launcherRemoved:
      RMDir "$INSTDIR"
  ${EndIf}
  Delete "$SMPROGRAMS\${NAME}.lnk"
  DeleteRegValue HKCU "${CLASSES}\.pdf\OpenWithProgids" "${PROGID}"
  DeleteRegKey /ifempty HKCU "${CLASSES}\.pdf\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "${CLASSES}\.pdf"
  DeleteRegKey HKCU "${CLASSES}\${PROGID}"
  DeleteRegKey HKCU "Software\BearPDF"
  DeleteRegValue HKCU "Software\RegisteredApplications" "${NAME}"
  DeleteRegKey HKCU "${UNINSTALL}"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

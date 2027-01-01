; Windows setup program. Installs for the current user, without administrator rights.
; Built by windows.sh.
Unicode true
CRCCheck force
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
Var stage
Var retries
Var problem

; A second setup or uninstaller must not interfere with the first transaction.
!macro SetupLock
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\${NAME} Setup") p.r0 ?e'
  Pop $1
  ${If} $0 == 0
  ${OrIf} $1 == 183
    MessageBox MB_OK|MB_ICONSTOP "Another ${NAME} setup is running." /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
  ; The OS releases the handle even on an interrupted install.
!macroend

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
  !insertmacro SetupLock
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
  !insertmacro SetupLock
  SetRegView 64
FunctionEnd

; The executable is always replaced last. Only touch our own files.
!macro Payload ACTION
  !insertmacro ${ACTION} "LICENSE.txt"
  !insertmacro ${ACTION} "Inter-LICENSE.txt"
  !insertmacro ${ACTION} "JetBrainsMono-OFL.txt"
  !insertmacro ${ACTION} "OCR-MODELS.md"
  !insertmacro ${ACTION} "uninstall.exe"
  !insertmacro ${ACTION} "bear-pdf.exe"
!macroend

!macro Discard ITEM
  Delete "$stage\${ITEM}"
  Delete "$stage\old-${ITEM}"
  Delete "$stage\absent-${ITEM}"
!macroend

Function DiscardStage
  !insertmacro Payload Discard
  RMDir "$stage"
FunctionEnd

; A failed backup stops the install before any live file changes.
!macro Backup ITEM
  ${If} ${FileExists} "$INSTDIR\${ITEM}"
    System::Call 'kernel32::CopyFileW(w "$INSTDIR\${ITEM}", w "$stage\old-${ITEM}", i 1) i.r0'
    StrCmp $0 1 +2
    Goto stageFailed
  ${Else}
    ClearErrors
    FileOpen $0 "$stage\absent-${ITEM}" w
    IfErrors stageFailed
    FileClose $0
  ${EndIf}
!macroend

!macro Replace ITEM
  ; MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH, same volume.
  ${Do}
    System::Call 'kernel32::MoveFileExW(w "$stage\${ITEM}", w "$INSTDIR\${ITEM}", i 9) i.r0'
    ${If} $0 == 1
      ${Break}
    ${EndIf}
    StrCmp $retries 0 replaceFailed
    IntOp $retries $retries - 1
    Sleep 250
  ${Loop}
!macroend

; A missing staged file crossed the atomic rename. Restoring a backup
; consumes it, so even an interrupted rollback can be retried.
!macro Restore ITEM
  ${IfNot} ${FileExists} "$stage\${ITEM}"
    ${If} ${FileExists} "$stage\old-${ITEM}"
      System::Call 'kernel32::MoveFileExW(w "$stage\old-${ITEM}", w "$INSTDIR\${ITEM}", i 9) i.r0'
      StrCmp $0 1 +2
      Goto rollbackFailed
    ${ElseIf} ${FileExists} "$stage\absent-${ITEM}"
      Delete "$INSTDIR\${ITEM}"
      IfFileExists "$INSTDIR\${ITEM}" rollbackFailed
    ${EndIf}
  ${EndIf}
!macroend

Function Recover
  ${If} ${FileExists} "$stage\pending"
    !insertmacro Payload Restore
    Delete "$stage\pending"
    IfFileExists "$stage\pending" rollbackFailed
  ${EndIf}
  Call DiscardStage
  Return
rollbackFailed:
  StrCpy $problem "Close ${NAME} and run setup again to finish restoring the previous version."
  Call FailSetup
FunctionEnd

Function FailSetup
  ; In-app updates are silent and the caller has already exited.
  ${If} $update == 1
    MessageBox MB_OK|MB_ICONSTOP "$problem"
  ${Else}
    MessageBox MB_OK|MB_ICONSTOP "$problem" /SD IDOK
  ${EndIf}
  SetErrorLevel 2
  Quit
FunctionEnd

; SHA-256 of the signed bytes in the ZIP. Use the Windows provider so a
; per-user installation needs neither PowerShell nor an external tool.
Function CheckProgram
  StrCpy $5 ""
  System::Call 'advapi32::CryptAcquireContextW(*p .r0, p 0, p 0, i 24, i 0xf0000000) i.r9'
  StrCmp $9 0 hashDone
  System::Call 'advapi32::CryptCreateHash(p r0, i 0x800c, p 0, i 0, *p .r1) i.r9'
  StrCmp $9 0 releaseProvider
  ClearErrors
  FileOpen $2 "$stage\bear-pdf.exe" r
  IfErrors releaseHash
  System::Alloc 65536
  Pop $3
  StrCmp $3 0 closeFile
  ${Do}
    System::Call 'kernel32::ReadFile(p r2, p r3, i 65536, *i .r4, p 0) i.r9'
    StrCmp $9 0 freeBuffer
    ${If} $4 == 0
      ${Break}
    ${EndIf}
    System::Call 'advapi32::CryptHashData(p r1, p r3, i r4, i 0) i.r9'
    StrCmp $9 0 freeBuffer
  ${Loop}
  System::Call 'advapi32::CryptGetHashParam(p r1, i 2, p r3, *i 32, i 0) i.r9'
  StrCmp $9 0 freeBuffer
  System::Call 'crypt32::CryptBinaryToStringW(p r3, i 32, i 0x4000000c, w .r5, *i 65) i.r9'
  StrCmp $9 0 +1 freeBuffer
  StrCpy $5 ""
freeBuffer:
  System::Free $3
closeFile:
  FileClose $2
releaseHash:
  System::Call 'advapi32::CryptDestroyHash(p r1)'
releaseProvider:
  System::Call 'advapi32::CryptReleaseContext(p r0, i 0)'
hashDone:
  StrCmp $5 "${BINARY_SHA256}" +2
  SetErrors
FunctionEnd

Section "Install"
  StrCpy $stage "$INSTDIR\.setup"
  Call Recover
  IfFileExists "$stage" stageFailed
  ClearErrors
  SetOutPath "$stage"
  IfErrors stageFailed
  SetOverwrite try
  File "/oname=bear-pdf.exe" "${BINARY}"
  File "/oname=LICENSE.txt" "..\LICENSE"
  File "/oname=Inter-LICENSE.txt" "..\assets\fonts\Inter-LICENSE.txt"
  File "/oname=JetBrainsMono-OFL.txt" "..\assets\fonts\JetBrainsMono-OFL.txt"
  File "/oname=OCR-MODELS.md" "..\assets\ocr\OCR-MODELS.md"
  WriteUninstaller "$stage\uninstall.exe"
  IfErrors stageFailed
  Call CheckProgram
  IfErrors stageFailed
  SetOutPath "$INSTDIR"
  !insertmacro Payload Backup
  ClearErrors
  FileOpen $0 "$stage\pending" w
  IfErrors stageFailed
  FileClose $0
  ; The caller exits just after launching /UPDATE. Allow up to 30 seconds.
  StrCpy $retries 0
  ${If} $update == 1
    StrCpy $retries 120
  ${EndIf}
  !insertmacro Payload Replace
  Delete "$stage\pending"
  IfFileExists "$stage\pending" replaceFailed
  Call DiscardStage
  Goto register
stageFailed:
  SetOutPath "$INSTDIR"
  Call DiscardStage
  StrCpy $problem "Setup could not prepare ${NAME}. Check free space, close the app and try again."
  Call FailSetup
replaceFailed:
  Call Recover
  StrCpy $problem "Setup could not replace ${NAME}. Close the app and try again."
  Call FailSetup
register:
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
    ClearErrors
    Exec '"$INSTDIR\bear-pdf.exe"'
    ${If} ${Errors}
      StrCpy $problem "The update was installed. Start ${NAME} from the Start menu."
      Call FailSetup
    ${EndIf}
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

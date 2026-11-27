; XELOXY professional setup, built with NSIS 3.13 and Modern UI 2.
; The wizard is NSIS. The file work is delegated to the tested Rust installer
; CLI, so there is only one implementation of the manifest, engine deployment
; and cleanup logic.

!define APP_NAME "XELOXY"
!ifndef APP_VERSION
  !define APP_VERSION "0.1.0"
!endif
!define APP_PUBLISHER "Symcora"
!define APP_ID "com.xeloxy.desktop"
!define APP_EXE "xeloxy-desktop.exe"
!define HELPER_EXE "xeloxy-computer.exe"
!define PLUGIN_DIR "plugins\xeloxy-computer"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\XELOXY"
!define PROFILE_POINTER "profile-path.txt"

; Where the verified payload files are read from.
;
; The payload is a build intermediate, so the build script points this at a
; folder under the repository's `.local` directory rather than leaving a
; copy of the release inside the source tree. The default keeps the
; script usable on its own: the payload sits beside it.
!ifndef PAYLOAD_DIR
  !define PAYLOAD_DIR "payload"
!endif

; Where the finished setup is written.
;
; The build script names an absolute path, so the setup lands beside the
; other published artifacts and never in the source tree. The default
; keeps the script usable on its own: the setup is written beside it.
!ifndef OUT_FILE
  !define OUT_FILE "XELOXY-Setup-${APP_VERSION}-x64.exe"
!endif

Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
Unicode True

!include "MUI2.nsh"
!include "nsDialogs.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

; ---------------------------------------------------------------- branding
!define MUI_ICON "branding\icon.ico"
!define MUI_UNICON "branding\icon.ico"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "branding\header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "branding\welcome.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "branding\welcome.bmp"

!define MUI_WELCOMEPAGE_TITLE "Welcome to the ${APP_NAME} setup"
!define MUI_WELCOMEPAGE_TEXT "This wizard installs ${APP_NAME} ${APP_VERSION} on your computer.$\r$\n$\r$\n${APP_NAME} is a local-first AI agent desktop application. Your conversations and settings stay in a separate user data folder and are kept when you uninstall.$\r$\n$\r$\nClick Next to continue."

!define MUI_LICENSEPAGE_TEXT_TOP "Please read this notice before continuing."
!define MUI_LICENSEPAGE_TEXT_BOTTOM "Click Continue to proceed with the installation."
!define MUI_LICENSEPAGE_BUTTON "Continue"

!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_COMPONENTSPAGE_TEXT_TOP "Choose what the setup should add to Windows."
!define MUI_COMPONENTSPAGE_TEXT_COMPLIST "Shortcuts"

!define MUI_DIRECTORYPAGE_TEXT_TOP "Choose where the ${APP_NAME} program files go. You do not need administrator rights."
!define MUI_DIRECTORYPAGE_TEXT_DESTINATION "Program folder"

!define MUI_INSTFILESPAGE_FINISHHEADER_TEXT "Installation complete"
!define MUI_INSTFILESPAGE_ABORTHEADER_TEXT "Installation interrupted"

!define MUI_FINISHPAGE_TITLE "${APP_NAME} is installed"
!define MUI_FINISHPAGE_TEXT "The setup has finished. You can start ${APP_NAME} now, or close this wizard and start it later from the Start Menu."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Start ${APP_NAME} now"
!define MUI_FINISHPAGE_NOREBOOTSUPPORT

!define MUI_ABORTWARNING
!define MUI_ABORTWARNING_TEXT "Are you sure you want to cancel the ${APP_NAME} setup?"

; ------------------------------------------------------------------- pages
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_HEADER_TEXT "Before you install"
!define MUI_PAGE_HEADER_SUBTEXT "An informational notice, not a legal agreement"
!insertmacro MUI_PAGE_LICENSE "license.txt"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
Page custom ProfilePageCreate ProfilePageLeave
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_WELCOME
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "English"

; ---------------------------------------------------------------- variables
Var ProfileDir
Var ProfileDialog
Var ProfileEdit
Var ProfileBrowse
Var ExistingProfile
Var InstallResult

; ------------------------------------------------------------------ startup
Function .onInit
  ; /PROFILE=<folder> is used by unattended testing so the profile can be
  ; placed in an isolated staging directory. An interactive customer never
  ; passes it and sees the profile page instead.
  ${GetParameters} $0
  ${GetOptions} $0 "/PROFILE=" $1
  ${If} $1 != ""
    StrCpy $ProfileDir "$1"
  ${EndIf}
FunctionEnd

; ------------------------------------------------------------ profile page
Function ProfilePageCreate
  ; A profile supplied on the command line means this page is skipped.
  ${If} $ProfileDir != ""
    Abort
  ${EndIf}

  ; Offer a user data folder. It is separate from the program folder so an
  ; uninstall never has to delete conversations. An existing profile is
  ; detected and offered instead of a fresh one.
  StrCpy $ExistingProfile ""

  ; The old installer wrote a pointer beside its program. If the registry
  ; names an older install, read its pointer and offer that profile so an
  ; upgrade keeps the person's conversations and skills.
  ReadRegStr $0 HKCU "${UNINST_KEY}" "InstallLocation"
  ${If} $0 != ""
    ${If} ${FileExists} "$0\${PROFILE_POINTER}"
      FileOpen $1 "$0\${PROFILE_POINTER}" r
      FileRead $1 $2
      FileClose $1
      ${If} $2 != ""
        IfFileExists "$2\config\xeloxy.json" 0 +2
          StrCpy $ExistingProfile "$2"
      ${EndIf}
    ${EndIf}
  ${EndIf}

  ${If} $ExistingProfile == ""
    StrCpy $ProfileDir "$LOCALAPPDATA\${APP_NAME}"
  ${Else}
    StrCpy $ProfileDir "$ExistingProfile"
  ${EndIf}

  !insertmacro MUI_HEADER_TEXT "User data folder" "Your conversations, settings and skills are kept here. Uninstalling does not remove them."

  nsDialogs::Create 1018
  Pop $ProfileDialog
  ${If} $ProfileDialog == error
    Abort
  ${EndIf}

  ${NSD_CreateLabel} 0 0 100% 40u "Choose where ${APP_NAME} keeps your user data. This is separate from the program folder and is preserved when you uninstall."
  Pop $0

  ${NSD_CreateLabel} 0 52u 100% 12u "User data folder"
  Pop $0

  ${NSD_CreateText} 0 68u 82% 14u "$ProfileDir"
  Pop $ProfileEdit

  ${NSD_CreateBrowseButton} 84% 66u 16% 18u "Browse..."
  Pop $ProfileBrowse
  ${NSD_OnClick} $ProfileBrowse ProfileBrowseClick

  nsDialogs::Show
FunctionEnd

Function ProfileBrowseClick
  ${NSD_GetText} $ProfileEdit $0
  nsDialogs::SelectFolderDialog "Choose the user data folder" "$0"
  Pop $1
  ${If} $1 != error
    ${NSD_SetText} $ProfileEdit "$1"
  ${EndIf}
FunctionEnd

Function ProfilePageLeave
  ${NSD_GetText} $ProfileEdit $ProfileDir
  ${If} $ProfileDir == ""
    MessageBox MB_OK|MB_ICONEXCLAMATION "Enter a user data folder."
    Abort
  ${EndIf}
FunctionEnd

; ------------------------------------------------------------- install code
Section "XELOXY application" SEC_APP
  SectionIn RO
  ; Stage the payload inside the install folder. This is a real directory
  ; that can be inspected if an install fails, and it is removed at the end.
  SetOutPath "$INSTDIR\_payload"
  DetailPrint "Unpacking the ${APP_NAME} payload..."
  ; The Rust installer places the helper beside the application executable
  ; and the plugin under the application's plugins folder. The staged paths
  ; match those final paths so verification and installation cannot drift.
  File "${PAYLOAD_DIR}\xeloxy.exe"
  File "${PAYLOAD_DIR}\xeloxy-desktop.exe"
  File "${PAYLOAD_DIR}\xeloxy-installer.exe"
  File "${PAYLOAD_DIR}\${HELPER_EXE}"
  SetOutPath "$INSTDIR\_payload\engine"
  File "${PAYLOAD_DIR}\engine\opencode2.exe"
  SetOutPath "$INSTDIR\_payload\${PLUGIN_DIR}"
  File /r "${PAYLOAD_DIR}\${PLUGIN_DIR}\*.*"

  DetailPrint "Installing the program files and the engine..."
  ${IfNot} ${FileExists} "$INSTDIR\_payload\xeloxy-installer.exe"
    DetailPrint "ERROR: the installer helper was not unpacked"
    MessageBox MB_OK|MB_ICONSTOP "The ${APP_NAME} setup could not unpack its installer helper."
    Abort
  ${EndIf}
  nsExec::ExecToLog '"$INSTDIR\_payload\xeloxy-installer.exe" install --target "$INSTDIR" --profile "$ProfileDir" --payload "$INSTDIR\_payload" --no-register'
  Pop $InstallResult
  DetailPrint "helper result: $InstallResult"
  ${If} $InstallResult != "0"
    MessageBox MB_OK|MB_ICONSTOP "The ${APP_NAME} installer reported an error (code $InstallResult). Nothing has been registered. See the installation details above."
    Abort
  ${EndIf}

  ; The Rust installer owns the manifest and the engine. NSIS owns the
  ; Windows identity, the shortcuts and the uninstaller.
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

  ; The staged payload is no longer needed once the Rust installer has
  ; copied the verified files into place.
  RMDir /r "$INSTDIR\_payload"

  WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

Section "Start Menu shortcut" SEC_START
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0 SW_SHOWNORMAL "" "${APP_NAME} ${APP_VERSION}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\uninstall.exe" "" "$INSTDIR\uninstall.exe" 0
SectionEnd

Section /o "Desktop shortcut" SEC_DESKTOP
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0 SW_SHOWNORMAL "" "${APP_NAME} ${APP_VERSION}"
SectionEnd

LangString DESC_SEC_APP ${LANG_ENGLISH} "The application, the engine and the user data pointer. This is always installed."
LangString DESC_SEC_START ${LANG_ENGLISH} "Add a shortcut to the Start Menu."
LangString DESC_SEC_DESKTOP ${LANG_ENGLISH} "Add a shortcut to the Desktop. Optional."
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_APP} $(DESC_SEC_APP)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_START} $(DESC_SEC_START)
  !insertmacro MUI_DESCRIPTION_TEXT ${SEC_DESKTOP} $(DESC_SEC_DESKTOP)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; ----------------------------------------------------------- uninstall code
Section "Uninstall"
  DetailPrint "Removing the ${APP_NAME} program files..."
  IfFileExists "$INSTDIR\xeloxy-installer.exe" 0 +3
    nsExec::ExecToLog '"$INSTDIR\xeloxy-installer.exe" uninstall --target "$INSTDIR"'
    Pop $0

  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"
  Delete "$DESKTOP\${APP_NAME}.lnk"

  ; The helper and plugin are part of the application payload. Remove the
  ; plugin recursively so nested plugin files cannot be left behind.
  Delete "$INSTDIR\${HELPER_EXE}"
  RMDir /r "$INSTDIR\${PLUGIN_DIR}"
  RMDir "$INSTDIR\plugins"

  DeleteRegKey HKCU "${UNINST_KEY}"

  ; NSIS runs the uninstaller from a temporary copy, so the file in the
  ; program folder can be removed here.
  Delete "$INSTDIR\uninstall.exe"

  ; The user data folder is deliberately left alone.
  DetailPrint "Your user data was kept."
SectionEnd

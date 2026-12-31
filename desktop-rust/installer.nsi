Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "WordFunc.nsh"

!ifndef APP_SOURCE
  !error "Pass /DAPP_SOURCE=... with the verified application folder"
!endif
!ifndef APP_OUTPUT
  !error "Pass /DAPP_OUTPUT=... with a new installer path"
!endif
!ifndef APP_ICON
  !error "Pass /DAPP_ICON=... with the application icon"
!endif
!ifndef APP_VERSION
  !error "Pass /DAPP_VERSION=... with the application version"
!endif

Name "Pirate Cinema ${APP_VERSION}"
OutFile "${APP_OUTPUT}"
InstallDir "$PROGRAMFILES64\Pirate Cinema"
RequestExecutionLevel admin
Var PreviousInstallDir
SetCompressor /SOLID lzma
SetCompressorDictSize 64
ShowInstDetails nevershow
ShowUninstDetails nevershow
Icon "${APP_ICON}"
UninstallIcon "${APP_ICON}"
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "Pirate Cinema"
VIAddVersionKey "FileDescription" "Pirate Cinema installer"
VIAddVersionKey "FileVersion" "${APP_VERSION}.0"
VIAddVersionKey "LegalCopyright" "Pirate Cinema contributors"

!define MUI_BGCOLOR "262329"
!define MUI_TEXTCOLOR "F6E2D3"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${__FILEDIR__}\packaging\installer-sidebar.bmp"
!define MUI_WELCOMEPAGE_TEXT "$(WelcomeCopy)"
!define MUI_LANGDLL_REGISTRY_ROOT "HKCU"
!define MUI_LANGDLL_REGISTRY_KEY "Software\Pirate Cinema\Installer"
!define MUI_LANGDLL_REGISTRY_VALUENAME "Language"
!define MUI_LANGDLL_ALWAYSSHOW
!define MUI_LANGDLL_INFO "Choose the installer language / Выберите язык установщика."
!insertmacro MUI_PAGE_WELCOME
!define MUI_COMPONENTSPAGE_NODESC
!insertmacro MUI_PAGE_COMPONENTS
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipUpgradeDirectory
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "English"

LangString WelcomeCopy ${LANG_RUSSIAN} "Установите или обновите Pirate Cinema. Медиатека, история просмотра и настройки сохраняются.$\r$\n$\r$\nНа следующих шагах можно выбрать ярлыки и папку установки."
LangString WelcomeCopy ${LANG_ENGLISH} "Install or update Pirate Cinema. Your library, viewing history and settings are kept.$\r$\n$\r$\nChoose your shortcuts and installation folder on the following pages."
LangString AppComponent ${LANG_RUSSIAN} "Pirate Cinema"
LangString AppComponent ${LANG_ENGLISH} "Pirate Cinema"
LangString DesktopShortcut ${LANG_RUSSIAN} "Ярлык на рабочий стол"
LangString DesktopShortcut ${LANG_ENGLISH} "Desktop shortcut"
LangString StartShortcut ${LANG_RUSSIAN} "Ярлык в меню «Пуск»"
LangString StartShortcut ${LANG_ENGLISH} "Start menu shortcut"

LangString RuntimeFailure ${LANG_RUSSIAN} "Не удалось установить Microsoft Visual C++ Runtime (код $0). Установка Pirate Cinema остановлена."
LangString RuntimeFailure ${LANG_ENGLISH} "Microsoft Visual C++ Runtime installation failed (code $0). Pirate Cinema installation was stopped."

Function EnsureVCRuntime
  ; The embedded Microsoft redistributable is checked before modifying any installed app files.
  ClearErrors
  ${GetFileVersion} "$PLUGINSDIR\vc_redist.x64.exe" $1
  IfErrors runtime_launch_failed
  ClearErrors
  ReadRegDWORD $2 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
  ${IfNot} ${Errors}
  ${AndIf} $2 == 1
    ClearErrors
    ReadRegStr $3 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Version"
    ${IfNot} ${Errors}
    ${AndIf} $3 != ""
      StrCpy $4 $3 1
      ${If} $4 == "v"
        StrCpy $3 $3 "" 1
      ${EndIf}
      ${VersionCompare} "$3" "$1" $4
      ${If} $4 == 0
      ${OrIf} $4 == 1
        DetailPrint "Visual C++ runtime $3 already meets bundled version $1."
        Return
      ${EndIf}
    ${EndIf}
  ${EndIf}
  StrCpy $0 -1
  ClearErrors
  ExecWait '"$PLUGINSDIR\vc_redist.x64.exe" /install /quiet /norestart' $0
  IfErrors runtime_launch_failed
  ${If} $0 == 0
    Return
  ${ElseIf} $0 == 3010
  ${OrIf} $0 == 1641
    SetRebootFlag true
    Return
  ${EndIf}
  Goto runtime_failed
runtime_launch_failed:
  StrCpy $0 -1
runtime_failed:
  SetErrorLevel 1
  MessageBox MB_OK|MB_ICONSTOP "$(RuntimeFailure)" /SD IDOK
  Abort
FunctionEnd

Function .onInit
  SetRegView 64
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Pirate Cinema requires 64-bit Windows."
    Abort
  ${EndIf}
  ReadRegStr $PreviousInstallDir HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PirateCinema" "InstallLocation"
  ${If} $PreviousInstallDir != ""
    StrCpy $INSTDIR $PreviousInstallDir
  ${EndIf}
  !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd

Function SkipUpgradeDirectory
  ${If} $PreviousInstallDir != ""
    Abort
  ${EndIf}
FunctionEnd

Function un.onInit
  SetRegView 64
  !insertmacro MUI_UNGETLANGUAGE
FunctionEnd

Section "$(AppComponent)" SEC_APP
  SectionIn RO
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "${APP_SOURCE}\vc_redist.x64.exe"
  Call EnsureVCRuntime
  nsExec::Exec '"$SYSDIR\taskkill.exe" /IM pirate-cinema.exe /T /F'
  nsExec::Exec '"$SYSDIR\taskkill.exe" /IM "Pirate Cinema.exe" /T /F'
  Sleep 700
  ${If} $PreviousInstallDir != ""
    Delete "$DESKTOP\Pirate Cinema.lnk"
    Delete "$SMPROGRAMS\Pirate Cinema.lnk"
  ${EndIf}
  SetOutPath "$INSTDIR"
  File "${APP_SOURCE}\pirate-cinema.exe"
  File "${APP_SOURCE}\README.md"
  File "${APP_SOURCE}\LICENSE"
  File "${APP_SOURCE}\THIRD_PARTY_NOTICES.md"
  File "${APP_SOURCE}\FX-Torrent-LICENSE"
  File /oname=pirate-cinema.ico "${APP_ICON}"
  SetOutPath "$INSTDIR\ffmpeg"
  File "${APP_SOURCE}\ffmpeg\ffmpeg.exe"
  !ifdef APP_FFMPEG_SOURCE
    File /oname=FFmpeg-SOURCE.tar.gz "${APP_FFMPEG_SOURCE}"
  !endif

  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall Pirate Cinema.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PirateCinema" "DisplayName" "Pirate Cinema"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PirateCinema" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PirateCinema" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PirateCinema" "UninstallString" "$\"$INSTDIR\Uninstall Pirate Cinema.exe$\""
  WriteRegStr HKCU "Software\Classes\magnet" "" "URL:Magnet link"
  WriteRegStr HKCU "Software\Classes\magnet" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\magnet\DefaultIcon" "" "$INSTDIR\pirate-cinema.ico"
  WriteRegStr HKCU "Software\Classes\magnet\shell\open\command" "" "$\"$INSTDIR\pirate-cinema.exe$\" $\"%1$\""
SectionEnd

Section "$(DesktopShortcut)"
  CreateShortcut "$DESKTOP\Pirate Cinema.lnk" "$INSTDIR\pirate-cinema.exe" "" "$INSTDIR\pirate-cinema.ico"
SectionEnd

Section "$(StartShortcut)"
  CreateShortcut "$SMPROGRAMS\Pirate Cinema.lnk" "$INSTDIR\pirate-cinema.exe" "" "$INSTDIR\pirate-cinema.ico"
SectionEnd

Function .onInstSuccess
  WriteRegStr HKCU "${MUI_LANGDLL_REGISTRY_KEY}" "${MUI_LANGDLL_REGISTRY_VALUENAME}" "$LANGUAGE"
FunctionEnd

Section "Uninstall"
  nsExec::Exec '"$SYSDIR\taskkill.exe" /IM pirate-cinema.exe /T /F'
  Sleep 700
  Delete "$DESKTOP\Pirate Cinema.lnk"
  Delete "$SMPROGRAMS\Pirate Cinema.lnk"
  Delete "$INSTDIR\pirate-cinema.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\FX-Torrent-LICENSE"
  Delete "$INSTDIR\pirate-cinema.ico"
  Delete "$INSTDIR\vc_redist.x64.exe"
  Delete "$INSTDIR\ffmpeg\ffmpeg.exe"
  Delete "$INSTDIR\ffmpeg\FFmpeg-SOURCE.tar.gz"
  Delete "$INSTDIR\Uninstall Pirate Cinema.exe"
  RMDir "$INSTDIR\ffmpeg"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PirateCinema"
  ReadRegStr $0 HKCU "Software\Classes\magnet\shell\open\command" ""
  StrCmp $0 "$\"$INSTDIR\pirate-cinema.exe$\" $\"%1$\"" 0 +2
  DeleteRegKey HKCU "Software\Classes\magnet"
SectionEnd

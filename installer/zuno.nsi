; Zuno's per-user installer (unsigned, English and Spanish). Built by installer/build.ps1:
;   makensis /INPUTCHARSET UTF8 /DVERSION=x.y.z /DBINARY=<zuno.exe> /DWINDOW=<zuno-setup.exe>
;     /DOUTFILE=<package.exe> zuno.nsi
;
; People see the window of crates/zuno-setup, which carries this package and runs it silently with
; /UI=<window>; the pages below are only for PCs without WebView2.
;
; It upgrades the Tauri builds (0.1.0 and earlier) in place: same folder, same uninstall entry
; (HKCU ...\Uninstall\Zuno) and the same HKCU\Software\Zuno\Zuno key. The install folder is also
; where Zuno keeps its catalog cache, so only the program files are ever removed from it; the
; config in %APPDATA%\Zuno is never touched unless the user asks the uninstaller to.
;
; Command line: /S silent, /P passive (progress only), /UPDATE (keep the existing shortcut choices),
; /R (start Zuno when a silent or passive install ends), /NS (no shortcuts), /D=<folder>.
; From the window: /UI=<window> (report progress to it), /DESKTOP=0|1 and /STARTUP=0|1 (its choices);
; the uninstaller takes /UI= and /DELETEDATA (settings and cache too).

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!ifndef VERSION | BINARY | WINDOW | OUTFILE
  !error "Pass /DVERSION= /DBINARY= /DWINDOW= /DOUTFILE= (see installer/build.ps1)"
!endif

!ifndef PRODUCT
  !define PRODUCT "Zuno"
!endif
!define EXE "zuno.exe"
!define WINDOW_EXE "zuno-setup.exe"
; Messages of crates/zuno-setup/src/window.rs and setup.rs.
!define WM_PROGRESS 0x8001
!define STILL_RUNNING 3
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT}"
!define APP_KEY "Software\${PRODUCT}\${PRODUCT}"
!define TOAST_KEY "Software\Classes\AppUserModelId\Morphy137.${PRODUCT}"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
; Tauri's WebView2 data folder (named after its bundle id).
!define TAURI_DATA "$LOCALAPPDATA\dev.zuno.launcher"

Name "${PRODUCT}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\${PRODUCT}"
InstallDirRegKey HKCU "${APP_KEY}" ""
BrandingText "${PRODUCT} ${VERSION}"

!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh
!include Sections.nsh

Var Passive
Var Updating
Var NoShortcuts
Var Relaunch
Var Ui
Var WantDesktop
Var WantStartup

; A file that cannot be written ends the install; skipping it would pass for a success.
AllowSkipFiles off

!macro Progress VALUE
  ${If} $Ui <> 0
    SendMessage $Ui ${WM_PROGRESS} ${VALUE} 0 /TIMEOUT=500
  ${EndIf}
!macroend
!define Progress "!insertmacro Progress"

!define MUI_ICON "..\resources\windows\zuno.ico"
!define MUI_UNICON "..\resources\windows\zuno.ico"
!define MUI_ABORTWARNING

!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipInteractivePage
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipFolderPage
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(createDesktop)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION CreateDesktopShortcut
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipInteractivePage
!define MUI_PAGE_CUSTOMFUNCTION_SHOW FinishPageShown
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Spanish"
!include "l10n\English.nsh"
!include "l10n\Spanish.nsh"

VIProductVersion "${VERSION}.0"
VIFileVersion "${VERSION}.0"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductName" "${PRODUCT}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileDescription" "${PRODUCT} Setup"
VIAddVersionKey /LANG=${LANG_ENGLISH} "CompanyName" "${PRODUCT}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "LegalCopyright" ""

; Closes the Zuno that runs from $INSTDIR: asks it to quit (zuno.exe --quit, as from its tray),
; then ends whatever is left after a few seconds (Tauri builds, which do not know --quit, at once).
!macro CLOSE_RUNNING_ZUNO un
  Function ${un}CloseRunningZuno
    DetailPrint "$(closingApp)"
    StrCpy $1 5
    ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "MainBinaryName"
    ${If} $0 != ""
      StrCpy $1 0
    ${ElseIf} ${FileExists} "$INSTDIR\${EXE}"
      nsExec::Exec '"$INSTDIR\${EXE}" --quit'
      Pop $0
    ${EndIf}
    ; The path goes through the environment so no quoting can break the command.
    System::Call 'kernel32::SetEnvironmentVariable(t "ZUNO_SETUP_EXE", t "$INSTDIR\${EXE}")'
    System::Call 'kernel32::SetEnvironmentVariable(t "ZUNO_SETUP_WAIT", t "$1")'
    nsExec::Exec '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "\
      function Find-Zuno { Get-CimInstance Win32_Process -Filter \"Name = $\'${EXE}$\'\" | Where-Object { $$_.ExecutablePath -eq $$env:ZUNO_SETUP_EXE } }; \
      $$deadline = (Get-Date).AddSeconds([int]$$env:ZUNO_SETUP_WAIT); \
      while ((Find-Zuno) -and (Get-Date) -lt $$deadline) { Start-Sleep -Milliseconds 200 }; \
      Find-Zuno | ForEach-Object { Stop-Process -Id $$_.ProcessId -Force -ErrorAction SilentlyContinue }"'
    Pop $0
    ; Let Windows release the image file.
    Sleep 300
    ${If} ${FileExists} "$INSTDIR\${EXE}"
      ClearErrors
      FileOpen $0 "$INSTDIR\${EXE}" a
      ${If} ${Errors}
        SetErrorLevel ${STILL_RUNNING}
        Abort
      ${EndIf}
      FileClose $0
    ${EndIf}
  FunctionEnd
!macroend
!insertmacro CLOSE_RUNNING_ZUNO ""
!insertmacro CLOSE_RUNNING_ZUNO "un."

Function .onInit
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/P" $R1
  ${IfNot} ${Errors}
    StrCpy $Passive 1
    SetAutoClose true
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/NS" $R1
  ${IfNot} ${Errors}
    StrCpy $NoShortcuts 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/R" $R1
  ${IfNot} ${Errors}
    StrCpy $Relaunch 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${IfNot} ${Errors}
    StrCpy $Updating 1
  ${EndIf}
  ${GetOptions} $R0 "/UI=" $Ui
  ${GetOptions} $R0 "/DESKTOP=" $WantDesktop
  ${GetOptions} $R0 "/STARTUP=" $WantStartup
  ReadRegStr $R1 HKCU "${UNINSTALL_KEY}" "UninstallString"
  ${If} $R1 != ""
    StrCpy $Updating 1
  ${EndIf}
FunctionEnd

Function SkipInteractivePage
  ${If} $Passive == 1
    Abort
  ${EndIf}
FunctionEnd

; An update keeps the folder it is in.
Function SkipFolderPage
  ${If} $Passive == 1
  ${OrIf} $Updating == 1
    Abort
  ${EndIf}
FunctionEnd

Function FinishPageShown
  ; An update keeps the desktop shortcut the user has (or deleted).
  ${If} $Updating == 1
  ${OrIf} $NoShortcuts == 1
    SendMessage $mui.FinishPage.ShowReadme ${BM_SETCHECK} 0 0
  ${EndIf}
FunctionEnd

Function CreateDesktopShortcut
  CreateShortcut "$DESKTOP\${PRODUCT}.lnk" "$INSTDIR\${EXE}"
FunctionEnd

Section "$(programSection)" SecProgram
  SectionIn RO
  ${Progress} 8
  SetOutPath "$INSTDIR"
  Call CloseRunningZuno
  ${Progress} 40
  File "/oname=${EXE}" "${BINARY}"
  File "/oname=${WINDOW_EXE}" "${WINDOW}"
  File "..\resources\windows\zuno.png"
  ${Progress} 75
  SetOutPath "$INSTDIR\docs"
  File "..\docs\agent-quotas.md"
  File "..\docs\agent-telemetry.md"
  SetOutPath "$INSTDIR\licenses"
  File "/oname=phosphor.txt" "..\resources\icons\phosphor\LICENSE.txt"
  File "/oname=tabler.txt" "..\resources\icons\tabler\LICENSE.txt"
  SetOutPath "$INSTDIR\scripts"
  File "..\scripts\agent_telemetry.py"
  File "..\scripts\claude-limits.cjs"
  File "..\scripts\claude-usage-collector.yaml"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  ${Progress} 85

  WriteRegStr HKCU "${APP_KEY}" "" "$INSTDIR"
  WriteRegStr HKCU "${APP_KEY}" "Installer Language" "$LANGUAGE"
  WriteRegStr HKCU "${TOAST_KEY}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKCU "${TOAST_KEY}" "IconUri" "$INSTDIR\zuno.png"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" '"$INSTDIR\${EXE}"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PRODUCT}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" '"$INSTDIR"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\${WINDOW_EXE}"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  SectionGetSize ${SecProgram} $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0
  ; Written by the Tauri installer; its absence tells the next update that Zuno knows --quit.
  DeleteRegValue HKCU "${UNINSTALL_KEY}" "MainBinaryName"

  ${If} $NoShortcuts != 1
    CreateShortcut "$SMPROGRAMS\${PRODUCT}.lnk" "$INSTDIR\${EXE}"
    ; Interactive installs ask on the finish page.
    ${If} $Updating != 1
    ${AndIf} $Passive == 1
      Call CreateDesktopShortcut
    ${EndIf}
    ${If} $Updating != 1
    ${AndIf} ${Silent}
    ${AndIf} $WantDesktop != "0"
      Call CreateDesktopShortcut
    ${EndIf}
  ${EndIf}

  ; Start with Windows stays on (or off) and points at this executable, unless it was just chosen.
  ${If} $WantStartup == "0"
    DeleteRegValue HKCU "${RUN_KEY}" "${PRODUCT}"
  ${EndIf}
  ReadRegStr $0 HKCU "${RUN_KEY}" "${PRODUCT}"
  ${If} $0 != ""
  ${OrIf} $WantStartup == "1"
    WriteRegStr HKCU "${RUN_KEY}" "${PRODUCT}" '"$INSTDIR\${EXE}"'
  ${EndIf}
  ${If} $WantStartup == "1"
    ; Turned off in Task Manager once: the choice made now is the one that counts.
    DeleteRegValue HKCU "${APPROVED_KEY}" "${PRODUCT}"
  ${EndIf}

  ; Zuno no longer uses WebView2: drop the Tauri build's browser data, nothing else.
  ${If} ${FileExists} "${TAURI_DATA}\EBWebView\*.*"
  ${OrIf} ${FileExists} "$INSTDIR\WebView2\*.*"
    DetailPrint "$(removingWebView2)"
    RMDir /r "${TAURI_DATA}\EBWebView"
    RMDir "${TAURI_DATA}"
    RMDir /r "$INSTDIR\WebView2"
  ${EndIf}
  ${Progress} 98
SectionEnd

Function .onInstSuccess
  ${If} $Relaunch == 1
    ${If} ${Silent}
    ${OrIf} $Passive == 1
      Exec '"$INSTDIR\${EXE}"'
    ${EndIf}
  ${EndIf}
FunctionEnd

; An update that failed gives back the Zuno it closed.
Function .onInstFailed
  ${If} $Relaunch == 1
  ${AndIf} ${FileExists} "$INSTDIR\${EXE}"
    Exec '"$INSTDIR\${EXE}"'
  ${EndIf}
FunctionEnd

Function un.onInit
  ReadRegStr $0 HKCU "${APP_KEY}" "Installer Language"
  ${If} $0 != ""
    StrCpy $LANGUAGE $0
  ${EndIf}
  ${GetParameters} $R0
  ${GetOptions} $R0 "/UI=" $Ui
  Call un.SelectData
FunctionEnd

Section "un.$(programSection)" UnSecProgram
  SectionIn RO
  ${Progress} 8
  Call un.CloseRunningZuno
  ${Progress} 45
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\${WINDOW_EXE}"
  Delete "$INSTDIR\zuno.png"
  Delete "$INSTDIR\uninstall.exe"
  Delete "$INSTDIR\docs\agent-quotas.md"
  Delete "$INSTDIR\docs\agent-telemetry.md"
  Delete "$INSTDIR\scripts\agent_telemetry.py"
  Delete "$INSTDIR\scripts\claude-limits.cjs"
  Delete "$INSTDIR\scripts\claude-usage-collector.yaml"
  Delete "$INSTDIR\licenses\phosphor.txt"
  Delete "$INSTDIR\licenses\tabler.txt"
  RMDir "$INSTDIR\licenses"
  RMDir "$INSTDIR\docs"
  RMDir "$INSTDIR\scripts"
  ; Only when empty: the catalog cache may share this folder.
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${PRODUCT}.lnk"
  Delete "$DESKTOP\${PRODUCT}.lnk"
  DeleteRegValue HKCU "${RUN_KEY}" "${PRODUCT}"
  DeleteRegValue HKCU "${APPROVED_KEY}" "${PRODUCT}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${TOAST_KEY}"
  DeleteRegKey HKCU "${APP_KEY}"
  DeleteRegKey /ifempty HKCU "Software\${PRODUCT}"
  ${Progress} 80
SectionEnd

Section /o "un.$(deleteAppData)" UnSecData
  RMDir /r "$APPDATA\${PRODUCT}"
  RMDir /r "$LOCALAPPDATA\${PRODUCT}"
SectionEnd

; Here, below the sections, because it needs the number of one.
Function un.SelectData
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/DELETEDATA" $R1
  ${IfNot} ${Errors}
    !insertmacro SelectSection ${UnSecData}
  ${EndIf}
FunctionEnd

!insertmacro MUI_UNFUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${UnSecProgram} "$(programSectionDesc)"
  !insertmacro MUI_DESCRIPTION_TEXT ${UnSecData} "$(deleteAppDataDesc)"
!insertmacro MUI_UNFUNCTION_DESCRIPTION_END

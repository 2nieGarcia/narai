; Installer hooks (tauri.conf.json > bundle > windows > nsis > installerHooks).

; Narai was called Keel up to 0.5.0, installed in %LOCALAPPDATA%\Keel. Remove that install first so
; the two never sit side by side. Its settings in %APPDATA%\app.keel.desktop are left alone: a silent
; uninstall keeps app data, and Narai copies settings.json from there on its first start.
!macro NSIS_HOOK_PREINSTALL
  ${If} ${FileExists} "$LOCALAPPDATA\Keel\uninstall.exe"
    nsExec::Exec 'taskkill /F /IM keel-desktop.exe'
    Pop $0
    ; _?= runs the uninstaller in place, so ExecWait really waits for it.
    ExecWait '"$LOCALAPPDATA\Keel\uninstall.exe" /S _?=$LOCALAPPDATA\Keel'
    Delete "$LOCALAPPDATA\Keel\uninstall.exe"
    RMDir "$LOCALAPPDATA\Keel"
  ${EndIf}
!macroend

; Windows keeps the old logo in its icon cache after an update. This (SHCNE_ASSOCCHANGED) makes it look again.
!macro NSIS_HOOK_POSTINSTALL
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
!macroend

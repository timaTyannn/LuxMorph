; LuxMorph's additions to Tauri's NSIS installer (tauri.conf.json bundle.windows.nsis.installerHooks).

; Uninstalling: «start with Windows» goes with the app, and with «Delete the application data» ticked
; the settings, the list of recent results and the logs go too (%APPDATA%\LuxMorph), and so does the
; unpacked PDFium (%LOCALAPPDATA%\LuxMorph). An update keeps them.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "LuxMorph"
    ${If} $DeleteAppDataCheckboxState = 1
      RMDir /r "$APPDATA\LuxMorph"
      RMDir /r "$LOCALAPPDATA\LuxMorph"
    ${EndIf}
  ${EndIf}
!macroend

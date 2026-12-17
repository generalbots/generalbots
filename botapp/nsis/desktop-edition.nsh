; #4179 — Desktop Edition registration/cleanup for the NSIS installer.
;
; Runs after the executable and icons are in $INSTDIR: creates the Start Menu
; General Bots group, one shortcut per app, the single desktop shortcut and
; Open With ProgIDs (never defaults), tracked in the Windows artifact manifest.
; PREUNINSTALL removes only owned artifacts and restores a still-valid prior
; handler when General Bots is still the default.

!macro NSIS_HOOK_POSTINSTALL
  IfFileExists "$INSTDIR\install-desktop.ps1" 0 +3
    DetailPrint "Registering General Bots shortcuts and file associations..."
    nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\install-desktop.ps1" -InstallDir "$INSTDIR" -Scope Machine'
    Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  IfFileExists "$INSTDIR\uninstall-desktop.ps1" 0 +3
    DetailPrint "Removing General Bots shortcuts and Open With registrations..."
    nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\uninstall-desktop.ps1" -InstallDir "$INSTDIR" -Scope Machine -Yes'
    Pop $0
!macroend

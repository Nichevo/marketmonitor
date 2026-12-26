; Added to the installer Tauri makes (bundle.windows.nsis.installerHooks in tauri.conf.json).

; "Update and restart" starts the installer and then closes the program. The installer's own check
; comes next: finding the program half closed, it fails to end it and gives up. So an update first
; waits, for up to 30 seconds, until Windows lets go of the program's file. A program that runs can't
; be opened for writing.
!macro NSIS_HOOK_PREINSTALL
  ${If} $UpdateMode = 1
  ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    Push $0
    Push $1
    StrCpy $1 0
    ${Do}
      ClearErrors
      FileOpen $0 "$INSTDIR\${MAINBINARYNAME}.exe" a
      ${IfNot} ${Errors}
        FileClose $0
        ${ExitDo}
      ${EndIf}
      IntOp $1 $1 + 1
      Sleep 250
    ${LoopUntil} $1 >= 120
    ClearErrors
    Pop $1
    Pop $0
  ${EndIf}
!macroend

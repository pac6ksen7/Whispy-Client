; Instalator Tauri sprawdza tylko, czy działa whispy-client.exe. W trakcie gry launcher jest
; zamknięty, a pilnuje jej whispy-game.exe, którego Windows nie pozwala wtedy podmienić.
!macro WaitForGame
  ${If} ${FileExists} "$INSTDIR\whispy-game.exe"
    ${Do}
      ClearErrors
      FileOpen $0 "$INSTDIR\whispy-game.exe" a
      ${IfNot} ${Errors}
        FileClose $0
        ${ExitDo}
      ${EndIf}
      StrCpy $1 "Minecraft is still running. Close the game and click Retry."
      ${If} $LANGUAGE = 1045
        StrCpy $1 "Minecraft jest jeszcze włączony. Zamknij grę i kliknij „Ponów próbę”."
      ${EndIf}
      ${If} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$1" /SD IDCANCEL IDCANCEL`
        Abort "$1"
      ${EndIf}
    ${Loop}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro WaitForGame
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro WaitForGame
!macroend

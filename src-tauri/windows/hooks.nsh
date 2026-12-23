; Pass the language selected in the Windows installer to the app's first run.
!macro NSIS_HOOK_POSTINSTALL
  CreateDirectory "$APPDATA\org.jwmultimedia.modern"
  FileOpen $R9 "$APPDATA\org.jwmultimedia.modern\installer-language.txt" w
  ${If} $LANGUAGE == 1034
    FileWrite $R9 "es"
  ${Else}
    FileWrite $R9 "en"
  ${EndIf}
  FileClose $R9
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$APPDATA\org.jwmultimedia.modern\installer-language.txt"
!macroend

; Bij een update is de oude versie soms nog aan het afsluiten. Even wachten voorkomt een mislukte installatie.
!macro NSIS_HOOK_PREINSTALL
  ${If} $UpdateMode = 1
    Sleep 1500
  ${EndIf}
!macroend

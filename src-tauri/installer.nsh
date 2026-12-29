; Bij een update is de oude versie soms nog aan het afsluiten. Even wachten voorkomt een mislukte installatie.
!macro NSIS_HOOK_PREINSTALL
  ${If} $UpdateMode = 1
    Sleep 1500
  ${EndIf}
!macroend

; Windows onthoudt iconen. Zonder dit seintje blijft na een update het oude icoon staan.
!macro NSIS_HOOK_POSTINSTALL
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
!macroend

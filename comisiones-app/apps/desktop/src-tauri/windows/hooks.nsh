!include LogicLib.nsh

!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\resources\servitec-server.exe" --upgrade-service' $0
  ${If} $0 != 0
    MessageBox MB_ICONEXCLAMATION|MB_OK "ServiTec se instaló, pero el servicio no pudo reiniciarse. Abre la aplicación como administrador para repararlo."
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\resources\servitec-server.exe" --uninstall-service' $0
  ${If} $0 != 0
    MessageBox MB_ICONSTOP|MB_OK "No se pudo detener y quitar el servicio ServiTec. La desinstalación se cancelará para evitar dejar un servicio huérfano."
    Abort
  ${EndIf}
!macroend
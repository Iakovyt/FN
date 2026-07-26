!macro FN_STOP_RUNNING_PROCESSES
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /T /IM fn-app.exe'
  Pop $R9
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /T /IM winws.exe'
  Pop $R9
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /T /IM TgWsProxy_headless.exe'
  Pop $R9
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /T /IM TgWsProxy_windows.exe'
  Pop $R9
  Sleep 500
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro FN_STOP_RUNNING_PROCESSES
!macroend

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Installing Microsoft Visual C++ Runtime..."
  IfFileExists "$INSTDIR\resources\prerequisites\VC_redist.x64.exe" vc_runtime_present 0
    MessageBox MB_ICONSTOP "Microsoft Visual C++ Runtime is missing from the FN installer."
    Abort

  vc_runtime_present:
  ExecWait '"$INSTDIR\resources\prerequisites\VC_redist.x64.exe" /install /quiet /norestart' $0
  StrCmp $0 "0" vc_runtime_ready
  StrCmp $0 "1638" vc_runtime_ready
  StrCmp $0 "3010" vc_runtime_ready
    MessageBox MB_ICONSTOP "Microsoft Visual C++ Runtime installation failed with code $0."
    Abort

  vc_runtime_ready:
  DetailPrint "FN offline components are ready for per-user initialization."
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro FN_STOP_RUNNING_PROCESSES
  nsExec::ExecToLog '"$SYSDIR\schtasks.exe" /Delete /TN "FN Autostart" /F'
  Pop $R9
!macroend

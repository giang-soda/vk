!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "SoTheoDoiThuBaoLanh"
  DeleteRegKey HKCU "Software\Classes\soda-baolanh"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\vn.sotheodoi.thubaolanh"
  nsExec::Exec 'schtasks.exe /Delete /TN "SoTheoDoiThuBaoLanh" /F'
  Pop $0
!macroend

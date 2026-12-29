Hit "Ringkasan pagi · Selasa" ; Start-Sleep 2; Shot "026-report"
while ((Get-Date).ToString("HH:mm") -lt "16:37") { Start-Sleep 1 }; Start-Sleep 6; Whole "026-fired"; Start-Sleep 12; Shot "026-chat"; Last 2; Words "fired" | Select-Object -Last 30

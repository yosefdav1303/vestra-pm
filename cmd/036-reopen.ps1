Get-Process Vestra | Format-Table Id,StartTime,MainWindowTitle | Out-String; Whole "036-closed"; [W]::All()
Start-Process $app; Start-Sleep 4; Place; Shot "036-open"
Hit "^Percakapan$" "Button"; Start-Sleep 1; Shot "036-list"; Words "list" | Select-Object -Last 14

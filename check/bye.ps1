# The uninstaller takes the sign-in task along and leaves the workspace.
Start-Process (Join-Path (Split-Path $app) "uninstall.exe") -ArgumentList "/S" -Wait; Start-Sleep 8
"BYE app left $(Test-Path $app) task left $(Task-There) run entry left $([bool](Get-ItemProperty $run -Name Vestra -ErrorAction SilentlyContinue)) workspace kept $(Test-Path $db)"

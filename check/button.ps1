# The update as a user does it: old chats in place, then the button in Settings of the old version.
param([string]$Old)
. "$PSScriptRoot\lib.ps1"
Install $Old
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
python check/seed.py $db check/answer.md; if ($LASTEXITCODE) { throw "seed" }
Open "assistant"; Rest 600 660; Shot "u-old-chat"; Stop-Vestra
python check/chats.py $db "OLD"; python check/dump.py $db before.json
Open "settings"; Hit "^Update$"; Start-Sleep 6; Rest 600 660; Shot "u-found"; Words "update page"
Hit "^(Update sekarang|Unduh dan pasang|Pasang update)" "Button"; Start-Sleep 3; Shot "u-pressed"
$from = Get-Date; $v = ""
while (((Get-Date) - $from).TotalSeconds -lt 150) { $v = (Get-Item $app -ErrorAction SilentlyContinue).VersionInfo.ProductVersion; if ($v -like "0.11.0*") { break }; Start-Sleep 2 }
"BUTTON version now $v after {0:N0} s" -f ((Get-Date) - $from).TotalSeconds
Start-Sleep 20; "BUTTON started again by itself $((Get-Process Vestra -ErrorAction SilentlyContinue | Measure-Object).Count)"; "app sha $((Get-FileHash $app).Hash)"
Stop-Vestra; python check/dump.py $db after.json; python check/compare.py before.json after.json
Open "assistant"; Rest 600 660; Shot "u-new-chat"; python check/chats.py $db "NEW"; Stop-Vestra
Open "settings"; Hit "^Update$"; Start-Sleep 6; Shot "u-new-page"; Stop-Vestra
if ($v -notlike "0.11.0*") { throw "not updated" }
exit 0

# Start with Windows: the sign-in task, what it opens, and that turning the entry off stops it.
$task = "Vestra at sign-in ($env:USERNAME)"; $run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$approved = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
function Count { (Get-Process Vestra -ErrorAction SilentlyContinue | Measure-Object).Count }
function Task-There { schtasks /query /tn $task *> $null; $LASTEXITCODE -eq 0 }
function Notch-After([int]$most) {
  $from = Get-Date
  while (((Get-Date) - $from).TotalSeconds -lt $most) { if ([W]::All() -match "(?m)^Vestra Notch True") { return "{0:N1} s" -f ((Get-Date) - $from).TotalSeconds }; Start-Sleep -Milliseconds 200 }
  "never in $most s"
}
"LOGIN run entry $((Get-ItemProperty $run -Name Vestra -ErrorAction SilentlyContinue).Vestra)"
"LOGIN task registered by the update $(Task-There)"
if (Task-There) { schtasks /query /tn $task /xml | Select-String "UserId|Command|Arguments|Batter|TimeLimit|RunLevel" }
"LOGIN explorer $((Get-Process explorer -ErrorAction SilentlyContinue | Measure-Object).Count) taskbar $([W]::FindWindow('Shell_TrayWnd', $null))"
Stop-Vestra; schtasks /run /tn $task
"LOGIN Notch shows after $(Notch-After 60)"; Start-Sleep 4
"LOGIN main window opened by the task $([W]::Main() -ne [IntPtr]::Zero) processes $(Count)"; [W]::All()
$script:x = [int]([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width / 2) - 500; $script:y = 0; Shot "login"
Start-Process $app -ArgumentList "--autostart"; Start-Sleep 8
"LOGIN a second start by Windows opens the main window $([W]::Main() -ne [IntPtr]::Zero) processes $(Count)"
Start-Process $app; Start-Sleep 10
"LOGIN a start by the user opens the main window $([W]::Main() -ne [IntPtr]::Zero) processes $(Count)"
Stop-Vestra
$kept = (Get-ItemProperty $run -Name Vestra).Vestra; $was = (Get-ItemProperty $approved -Name Vestra -ErrorAction SilentlyContinue).Vestra
New-Item $approved -Force -ErrorAction SilentlyContinue | Out-Null
Set-ItemProperty $approved -Name Vestra -Type Binary -Value ([byte[]](3,0,0,0,0,0,0,0,0,0,0,0))
schtasks /run /tn $task; Start-Sleep 12; "LOGIN turned off in Task Manager: processes $(Count)"; Stop-Vestra
Remove-ItemProperty $approved -Name Vestra; if ($was) { Set-ItemProperty $approved -Name Vestra -Type Binary -Value $was }
Remove-ItemProperty $run -Name Vestra; schtasks /run /tn $task; Start-Sleep 12; "LOGIN entry removed: processes $(Count)"; Stop-Vestra
Set-ItemProperty $run -Name Vestra -Value $kept
Open "notes"; Rest 600 660; Shot "notes"; Stop-Vestra

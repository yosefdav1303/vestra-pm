# The bot's face in the Notch: beside another app, with Vestra minimized, and under a full screen app.
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class N {
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int c);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr w);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint a, uint b, IntPtr c, uint f);
  [DllImport("shell32.dll")] public static extern int SHQueryUserNotificationState(out int s);
}
"@
$model = Start-Process python -ArgumentList "check/model.py" -PassThru -RedirectStandardOutput model.txt -WindowStyle Hidden
python -c "import sqlite3,sys,time; c=sqlite3.connect(sys.argv[1]); [c.execute('INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value',(k,v,int(time.time()))) for k,v in [('provider.kind','ollama'),('provider.name','Ollama'),('provider.model','fake'),('provider.url','http://127.0.0.1:11434'),('native.theme','dark')]]; c.commit()" $db
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
"screen $screen"
function Watch([string]$name, [int]$seconds, [hashtable]$at) {
  $sheet = New-Object System.Drawing.Bitmap 520, (46 * $seconds); $g = [System.Drawing.Graphics]::FromImage($sheet)
  $font = New-Object System.Drawing.Font "Consolas", 11; $start = Get-Date; $line = "$name states"
  foreach ($i in 0..($seconds - 1)) {
    while (((Get-Date) - $start).TotalSeconds -lt $i) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 20 }
    if ($at.ContainsKey($i)) { & $at[$i] }
    $g.CopyFromScreen([int]($screen.Width / 2) - 220, 0, 80, (46 * $i), (New-Object System.Drawing.Size 440, 44))
    $g.DrawString("$i s", $font, [System.Drawing.Brushes]::Yellow, 4, (46 * $i + 12))
    $q = 0; [N]::SHQueryUserNotificationState([ref]$q) | Out-Null; $line += " $i=$q"
  }
  $line; $sheet.Save("$PWD\$name.jpg", [System.Drawing.Imaging.ImageFormat]::Jpeg); $g.Dispose(); $sheet.Dispose()
  "@@IMG $name"; [Convert]::ToBase64String([IO.File]::ReadAllBytes("$PWD\$name.jpg")) -split "(.{4000})" | Where-Object { $_ } | ForEach-Object { "@@ $_" }; "@@END"
}
function Ask([string]$words) {
  Press 600 632; [System.Windows.Forms.SendKeys]::SendWait($words); Start-Sleep -Milliseconds 500; [System.Windows.Forms.SendKeys]::SendWait("{ENTER}"); Start-Sleep -Milliseconds 400
}
"animations on $([N]::SystemParametersInfo(0x1043, 0, [IntPtr]1, 3))"
Open "assistant"; $main = [W]::Main(); Press 890 68
Ask "tulis satu kalimat tentang kopi"; Shot "bot-asked"
[N]::ShowWindow($main, 6) | Out-Null; [W]::SetCursorPos(300, 500) | Out-Null
"minimized $([N]::IsIconic($main))"
Watch "bot-minimized" 24 @{}
# A press on the pill while it says done opens that chat again.
[N]::ShowWindow($main, 9) | Out-Null; [W]::SetForegroundWindow($main) | Out-Null; Start-Sleep 2
Shot "bot-answered"
Ask "satu kalimat lagi tentang teh"; [N]::ShowWindow($main, 6) | Out-Null; [W]::SetCursorPos(300, 500) | Out-Null
Watch "bot-press" 20 @{ 13 = { [W]::SetCursorPos([int]($screen.Width / 2), 12) | Out-Null; Start-Sleep -Milliseconds 150; [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); [W]::SetCursorPos(300, 500) | Out-Null } }
"after the press minimized $([N]::IsIconic($main)) front $([N]::GetForegroundWindow() -eq $main)"
[N]::ShowWindow($main, 9) | Out-Null; [W]::SetForegroundWindow($main) | Out-Null; Start-Sleep 2; Shot "bot-pressed"
[N]::ShowWindow($main, 9) | Out-Null; [W]::SetForegroundWindow($main) | Out-Null; Start-Sleep 2
"x" > fail.txt; Ask "coba gagal sekali"; [N]::ShowWindow($main, 6) | Out-Null; [W]::SetCursorPos(300, 500) | Out-Null
Watch "bot-failed" 18 @{}
[N]::ShowWindow($main, 9) | Out-Null; [W]::SetForegroundWindow($main) | Out-Null; Start-Sleep 2; Shot "bot-end"
Watch "bot-looked" 3 @{}
Remove-Item fail.txt
# Windows keeps quiet in the first hour of a new user, so that hour is over first.
$q = 0; Set-Date (Get-Date).AddHours(3) | Out-Null; Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue; Start-Sleep 8
[N]::SHQueryUserNotificationState([ref]$q) | Out-Null; "state after the first hour $q"
[W]::SetForegroundWindow($main) | Out-Null; Start-Sleep 2
Ask "satu kalimat lagi tentang susu"; [N]::ShowWindow($main, 6) | Out-Null
$full = New-Object System.Windows.Forms.Form; $full.FormBorderStyle = "None"; $full.BackColor = "DarkGreen"; $full.Bounds = $screen; $full.StartPosition = "Manual"
$full.Show(); $full.Bounds = $screen; $full.Activate(); [W]::SetForegroundWindow($full.Handle) | Out-Null
Watch "bot-fullscreen" 28 @{ 17 = { $full.WindowState = "Minimized"; $full.Hide() } }
Set-Date (Get-Date).AddHours(-3) | Out-Null
"alive $((Get-Process Vestra -ErrorAction SilentlyContinue | Measure-Object).Count)"
Stop-Vestra; Stop-Process -Id $model.Id -Force; Get-Content model.txt; "PROMPT"; Get-Content prompt.txt -Encoding utf8 | ForEach-Object { $_.Substring(0, [Math]::Min(150, $_.Length)) } | Select-Object -First 400

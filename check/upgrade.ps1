param([string]$OldSetup, [string]$NewSetup)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] public struct P { public int x, y; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out R r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out R r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr w, ref P p);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr a, int x, int y, int cx, int cy, uint f);
  private delegate bool Each(IntPtr w, IntPtr d);
  [DllImport("user32.dll")] private static extern bool EnumWindows(Each e, IntPtr d);
  [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(IntPtr w, System.Text.StringBuilder s, int n);
  static string Title(IntPtr w) { var s = new System.Text.StringBuilder(200); GetWindowText(w, s, 200); return s.ToString(); }
  static bool Ours(IntPtr w) { uint p; GetWindowThreadProcessId(w, out p); try { return System.Diagnostics.Process.GetProcessById((int)p).ProcessName == "Vestra"; } catch { return false; } }
  // The main window is the one of ours that is tall enough; the Notch and widgets are small.
  public static IntPtr Main() {
    var found = IntPtr.Zero;
    EnumWindows((w, d) => { R r; if (IsWindowVisible(w) && Ours(w) && Title(w) == "Vestra" && GetWindowRect(w, out r) && r.b - r.t > 380) { found = w; return false; } return true; }, IntPtr.Zero);
    return found;
  }
  public static string All() {
    var s = "";
    EnumWindows((w, d) => { R r; GetWindowRect(w, out r); if (Ours(w)) s += Title(w) + " " + IsWindowVisible(w) + " " + r.l + "," + r.t + "," + r.r + "," + r.b + "\n"; return true; }, IntPtr.Zero);
    return s;
  }
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
}
"@
$script:x = 0; $script:y = 0
function Place {
  $w = [IntPtr]::Zero
  foreach ($i in 1..25) {
    $w = [W]::Main()
    if ($w -ne [IntPtr]::Zero) { break }
    Start-Sleep -Seconds 1
  }
  if ($w -eq [IntPtr]::Zero) {
    $script:x = 0; $script:y = 0; Shot "no-window"
    Get-Process Vestra -ErrorAction SilentlyContinue | Format-List Id, MainWindowTitle, StartTime
    [W]::All()
    throw "no Vestra window"
  }
  Start-Sleep -Seconds 3
  $o = New-Object W+R; $c = New-Object W+R
  [W]::GetWindowRect($w, [ref]$o) | Out-Null; [W]::GetClientRect($w, [ref]$c) | Out-Null
  $dw = ($o.r - $o.l) - $c.r; $dh = ($o.b - $o.t) - $c.b
  [W]::SetWindowPos($w, [IntPtr]::Zero, 12, 56, 1000 + $dw, 680 + $dh, 0) | Out-Null
  [W]::SetForegroundWindow($w) | Out-Null
  Start-Sleep -Milliseconds 900
  $p = New-Object W+P; [W]::ClientToScreen($w, [ref]$p) | Out-Null; [W]::GetClientRect($w, [ref]$c) | Out-Null
  $script:x = $p.x; $script:y = $p.y
  "client $($c.r)x$($c.b) at $($p.x),$($p.y)"
}
function Press([int]$a, [int]$b) {
  [W]::SetCursorPos($script:x + $a, $script:y + $b) | Out-Null; Start-Sleep -Milliseconds 400
  [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 1100
}
function Rest([int]$a, [int]$b) { [W]::SetCursorPos($script:x + $a, $script:y + $b) | Out-Null; Start-Sleep -Milliseconds 900 }
function Shot([string]$name) {
  $b = New-Object System.Drawing.Bitmap 1000, 680
  $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($script:x, $script:y, 0, 0, $b.Size)
  $jpeg = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq "image/jpeg"
  $q = New-Object System.Drawing.Imaging.EncoderParameters 1
  $q.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter ([System.Drawing.Imaging.Encoder]::Quality), ([long]82)
  $b.Save("$PWD\$name.jpg", $jpeg, $q); $g.Dispose(); $b.Dispose()
  "Screenshot saved: $name.jpg"
}
$app = Join-Path $env:LOCALAPPDATA "Programs\Vestra Rune\Vestra.exe"
$db = Join-Path $env:APPDATA "com.vestra.productivity\workspace\.vestra\workspace.db"
function Stop-Vestra { Get-Process Vestra -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 2 }
function Install([string]$setup) {
  $installer = Start-Process $setup -ArgumentList "/S" -Wait -PassThru; if ($installer.ExitCode -ne 0) { throw "installer exit $($installer.ExitCode)" }; Start-Sleep -Seconds 4; Stop-Vestra
  if (-not (Test-Path $script:app)) { throw "not installed" }
  "installed $script:app version $((Get-Item $script:app).VersionInfo.ProductVersion) sha $((Get-FileHash $script:app).Hash)"
}
function Open([string]$page) {
  $p = Start-Process $script:app -ArgumentList $page -PassThru; Start-Sleep -Seconds 9
  if ($p.HasExited) { throw "Vestra closed by itself" }
  Place
}

function Notch([string]$name) {
  $w = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width
  $b = New-Object System.Drawing.Bitmap 700, 120; $g = [System.Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen([int]($w / 2) - 350, 0, 0, 0, $b.Size); $b.Save("$PWD\$name.jpg", [System.Drawing.Imaging.ImageFormat]::Jpeg); $g.Dispose(); $b.Dispose()
  "Screenshot saved: $name.jpg"
}
function Ask([string]$words) {
  Press 600 632; [System.Windows.Forms.SendKeys]::SendWait($words); Start-Sleep -Milliseconds 500; [System.Windows.Forms.SendKeys]::SendWait("{ENTER}"); Start-Sleep -Seconds 9
}
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class N { [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int c); [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr w); }
"@
function Runs { python check/look.py $db "$args" }
# Waits until n reports are there, at most this many seconds.
function Wait-Report([int]$n, [int]$most) {
  $from = Get-Date
  while (((Get-Date) - $from).TotalSeconds -lt $most) {
    [int]$have = python -c "import sqlite3,sys; print(sqlite3.connect(sys.argv[1]).execute('SELECT count(*) FROM bot_runs').fetchone()[0])" $db
    if ($have -ge $n) { Start-Sleep -Seconds 7; "report $n came at $(Get-Date -Format HH:mm:ss)"; return }
    Start-Sleep -Seconds 3
  }
  throw "report $n NEVER came"
}
# Presses the words of the card in the Notch, as a user does.
function Press-Notch {
  $w = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width
  [W]::SetCursorPos([int]($w / 2) - 40, 30) | Out-Null; Start-Sleep -Milliseconds 1500
  [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Seconds 4
}
function Check([string]$phase) {
  python check/upgrade.py $db $phase
  if ($LASTEXITCODE -ne 0) { throw "assertion failed: $phase" }
}
# Installed queue UAT: wait for a deterministic synthetic model reply, never a network service.
function Wait-Turn([string]$needle, [int]$most) {
  $from = Get-Date
  while (((Get-Date) - $from).TotalSeconds -lt $most) {
    [int]$found = python -c "import json,sqlite3,sys; d=json.loads(sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',('native.chats',)).fetchone()[0]); print(int(any(not mine and sys.argv[2] in words for c in d['chats'] for mine,words in c['turns'])))" $db $needle
    if ($found -eq 1) { Start-Sleep -Seconds 3; return }
    Start-Sleep -Seconds 2
  }
  throw "Timed out waiting for synthetic reply: $needle"
}
$env:VESTRA_LANG = "id"
Install $OldSetup
$oldHash = (Get-FileHash $app).Hash
$oldVersion = (Get-Item $app).VersionInfo.ProductVersion
if ($oldVersion -notmatch '^0\.11\.0') { throw "unexpected old version $oldVersion" }
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
Check "seed"
Open "assistant"; Shot "upgrade-old"; Stop-Vestra
Check "before"
Install $NewSetup
$newHash = (Get-FileHash $app).Hash
$newVersion = (Get-Item $app).VersionInfo.ProductVersion
if ($newHash -eq $oldHash -or $newVersion -notmatch '^0\.11\.1') { throw "incorrect upgraded executable version: $newVersion" }
$model = Start-Process python -ArgumentList "check/upgrade-model.py" -PassThru -RedirectStandardOutput model.txt -RedirectStandardError modelerr.txt -WindowStyle Hidden
try {
  Open "assistant"; Check "after"; Shot "upgrade-new"
  Ask "tolong atur tiga hal itu untukku"
  Check "pending"; Shot "upgrade-pending"
  Ask "ya aktifkan"
  Check "scheduled"; Shot "upgrade-scheduled"
  $main = [W]::Main(); [N]::ShowWindow($main, 6) | Out-Null
  [W]::SetCursorPos(300, 500) | Out-Null
  Wait-Report 1 240
  Notch "upgrade-notice"; Press-Notch; Place; Check "report"; Shot "upgrade-report"
  Stop-Vestra; Open "assistant"; Check "restart"; Shot "upgrade-restart"
  # A separate future-dated routine is started manually, then retried while its local
  # model worker is delayed. Only one additional report may be created.
  Ask "tolong buat uat retry itu untukku"
  Check "routine_retry_pending"
  Ask "ya aktifkan"
  Check "routine_retry_scheduled"
  # Use the exact installed executable's native keyed UI tooling instead of brittle
  # screen positions after the approval card changes the layout.
  Stop-Vestra
  @'
[
  {"t":0.05,"type":"tap","key":"chat-input","wait_s":5.0},
  {"t":0.15,"type":"type","text":"jalankan rutinitas uat retry","every":0.02},
  {"t":1.0,"type":"key","name":"Enter"},
  {"t":1.1,"type":"tap","key":"routine-running-notice","wait_s":10.0},
  {"t":1.3,"type":"tap","key":"chat-input","wait_s":2.0},
  {"t":1.4,"type":"type","text":"jalankan rutinitas uat retry","every":0.02},
  {"t":2.3,"type":"key","name":"Enter"},
  {"t":2.5,"type":"tap","key":"chat-input","wait_s":2.0},
  {"t":2.6,"type":"type","text":"jalankan rutinitas uat retry","every":0.02},
  {"t":3.5,"type":"key","name":"Enter"},
  {"t":3.7,"type":"tap","key":"bot-reports-0","wait_s":100.0}
]
'@ | Set-Content -Encoding utf8NoBOM "$PWD\retry-script.json"
  $env:VESTRA_WORKSPACE_ROOT = Split-Path (Split-Path $db -Parent) -Parent
  $headless = Start-Process $app -ArgumentList @("--script","$PWD\retry-script.json","--tree","$PWD\retry-tree.json","--snap","$PWD\retry-snap.png","--at","5.0","--fps","20","--scale","1","assistant") -Wait -PassThru -RedirectStandardOutput retry-headless.txt -RedirectStandardError retry-headless-error.txt
  if ($headless.ExitCode -ne 0 -or -not (Test-Path retry-tree.json) -or -not (Test-Path retry-snap.png)) { Get-Content retry-headless.txt,retry-headless-error.txt; throw "Installed keyed retry script failed" }
  Check "routine_retry_done"
  if ((Get-Content retry-tree.json -Raw).Contains('"routine-running-notice"')) { throw "Stale routine notice in completed UI tree" }
  Open "assistant"; Shot "upgrade-routine-done"
  # Real installed composer, fake local model delays the first reply so later messages must queue.
  Ask "Jawab singkat uat queue first pelan pelan"
  Ask "Jawab singkat uat queue second"
  Ask "Jawab singkat uat queue third"
  Check "queue_wait"; Shot "upgrade-queue-wait"
  Wait-Turn "UAT_QUEUE_THIRD_OK" 150
  Check "queue_drained"; Shot "upgrade-queue-drained"
  Ask "Jawab singkat uat queue approval pelan pelan"
  Ask "iya"
  Check "queue_approval_wait"; Shot "upgrade-approval-wait"
  Wait-Turn "UAT_APPROVAL" 100
  Check "queue_approval"; Shot "upgrade-approval-paused"
  Stop-Vestra; Open "assistant"; Check "queue_restart"; Shot "upgrade-queue-restart"
  Stop-Vestra; Check "queue_restart"
  # Open the pre-existing synthetic note and Canvas through the installed app.
  # Feature interactions are checked separately by exact native runtime tests.
  Open "notes"; Shot "upgrade-existing-note"; Stop-Vestra; Check "notes_smoke"
  Open "canvas"; Shot "upgrade-existing-canvas"; Stop-Vestra; Check "canvas_smoke"
  # The report phase was already asserted before the additional queue messages.
  # Restore the exact disposable pre-upgrade backup, then verify with the previous installer.
  $workspace = Split-Path (Split-Path $db -Parent) -Parent
  Move-Item $workspace "$PWD\upgrade-candidate-workspace"
  Copy-Item "$PWD\upgrade-backup" $workspace -Recurse
  Install $OldSetup
  Open "assistant"; Stop-Vestra; Check "restored"
  "UPGRADE_UAT_PASS old=$oldVersion new=$newVersion original chat IDs, messages, managed asset, routine report/retry, installed queue FIFO/approval/restart and backup restoration verified"
} finally {
  Stop-Vestra
  if ($model -and -not $model.HasExited) { Stop-Process -Id $model.Id -Force }
  Get-Content model.txt, modelerr.txt | Select-Object -First 60
}

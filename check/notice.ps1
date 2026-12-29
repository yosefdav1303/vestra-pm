param([string]$Setup, [string]$New, [string]$Tag)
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
  "@@IMG $name"; [Convert]::ToBase64String([IO.File]::ReadAllBytes("$PWD\$name.jpg")) -split "(.{4000})" | Where-Object { $_ } | ForEach-Object { "@@ $_" }; "@@END"
}
$app = Join-Path $env:LOCALAPPDATA "Programs\Vestra Rune\Vestra.exe"
$db = Join-Path $env:APPDATA "com.vestra.productivity\workspace\.vestra\workspace.db"
function Stop-Vestra { Get-Process Vestra -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 2 }
function Install([string]$setup) {
  Start-Process $setup -ArgumentList "/S" -Wait; Start-Sleep -Seconds 4; Stop-Vestra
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
  "@@IMG $name"; [Convert]::ToBase64String([IO.File]::ReadAllBytes("$PWD\$name.jpg")) -split "(.{4000})" | Where-Object { $_ } | ForEach-Object { "@@ $_" }; "@@END"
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
  "report $n NEVER came"
}
# Presses the words of the card in the Notch, as a user does.
function Press-Notch {
  $w = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width
  [W]::SetCursorPos([int]($w / 2) - 40, 30) | Out-Null; Start-Sleep -Milliseconds 1500
  [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Seconds 4
}
Install $Setup
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
python check/fill.py $db; if ($LASTEXITCODE) { throw "fill" }
$model = Start-Process python -ArgumentList "check/plan.py" -PassThru -RedirectStandardOutput model.txt -RedirectStandardError modelerr.txt -WindowStyle Hidden
Open "assistant"; $main = [W]::Main(); Rest 600 660; Shot "$Tag-1-start"
Ask "tolong atur tiga hal itu untukku"; Rest 600 560; Shot "$Tag-2-scheduled"; Runs "scheduled"
# 1. Vestra is minimized when the first report comes, and its card in the Notch is pressed.
[N]::ShowWindow($main, 6) | Out-Null; [W]::SetCursorPos(300, 500) | Out-Null
Wait-Report 1 260; Notch "$Tag-3-notch"; Press-Notch
"minimized after the press $([N]::IsIconic($main))"; Place; Rest 600 560; Shot "$Tag-4-opened"; Runs "opened 1"
# The user updates, and the chat the old version covered is back.
Stop-Vestra; Install $New; Open "assistant"; $main = [W]::Main(); Rest 600 560; Shot "$Tag-4b-updated"; Runs "updated"
# 2. The second one comes while Vestra is minimized again, now under a long chat.
[N]::ShowWindow($main, 6) | Out-Null; [W]::SetCursorPos(300, 500) | Out-Null
Wait-Report 2 420; Press-Notch; Place; Rest 600 560; Shot "$Tag-5-long-chat"; Runs "opened 2"
Ask "ceritakan satu hal pelan pelan"; Start-Sleep 36; Rest 600 560; Shot "$Tag-6-goes-on"; Runs "answered"
# 3. The app is started again.
Stop-Vestra; Open "assistant"; Rest 600 560; Shot "$Tag-7-restarted"; Runs "restarted"
# 4. The window is closed, and only the Notch runs, when the third one comes.
Stop-Vestra; Start-Process $app -ArgumentList "--autostart"; Start-Sleep 8; [W]::SetCursorPos(300, 500) | Out-Null
Wait-Report 3 300; Notch "$Tag-8-notch-closed"; Press-Notch; Start-Sleep 5; Place; Rest 300 560; Shot "$Tag-9-closed-opened"; Runs "opened 3"
Stop-Vestra; Stop-Process -Id $model.Id -Force; Get-Content model.txt, modelerr.txt | Select-Object -First 60
exit 0

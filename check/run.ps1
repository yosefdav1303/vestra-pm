param([string]$Old, [string]$New)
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
function Theme([string]$name) {
  python -c "import sqlite3,sys,time; c=sqlite3.connect(sys.argv[1]); c.execute('INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value',('native.theme',sys.argv[2],int(time.time()))); c.commit()" $db $name
}
function Tour([string]$tag, [bool]$flows) {
  Open "projects"; Rest 600 640; Shot "$tag-projects"
  Rest 70 22; Shot "$tag-switcher"
  Stop-Vestra; Open "assistant"; Rest 600 660; Shot "$tag-bot"
  if ($flows) {
    Press 939 297; Rest 900 500; Shot "$tag-flow-full"
    Press 505 639; Press 505 639; Rest 900 500; Shot "$tag-flow-zoomed"
    Press 967 33; Rest 600 660; Shot "$tag-flow-closed"
    Press 73 22; Shot "$tag-menu"
  }
  Stop-Vestra
}
Install $Old
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
python check/seed.py $db check/answer.md; if ($LASTEXITCODE) { throw "seed" }
if ($env:TOUR) { Theme "light"; Tour "old-light" $false; Theme "dark"; Tour "old-dark" $false }
# A report opened in the old version covers the chat, as David saw it.
Open "assistant"; Rest 600 660; Shot "old-chat"; Press 400 138; Rest 600 660; Shot "old-covered"; Stop-Vestra
python check/chats.py $db "OLD"
python check/dump.py $db before.json; if ($LASTEXITCODE) { throw "dump" }
Install $New
if ($env:TOUR) { Tour "new-dark" $true }
python check/dump.py $db after.json; if ($LASTEXITCODE) { throw "dump" }
python check/compare.py before.json after.json; $same = $LASTEXITCODE
Open "assistant"; Rest 600 660; Shot "new-back"; Press 400 101; Rest 600 660; Shot "new-joined"
Press 912 22; Rest 600 660; Shot "new-history"; Stop-Vestra
python check/chats.py $db "NEW"
Open "assistant"; Rest 600 660; Shot "new-restarted"; Stop-Vestra
if ($env:TOUR) { Theme "light"; Tour "new-light" $true }
Open "projects"; Press 904 162; Rest 600 660; Shot "restored-projects"; Stop-Vestra
Theme "dark"; Open "archive"; Rest 600 660; Shot "archive"; Stop-Vestra
python -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); print('RESTORED', c.execute('SELECT p.status, count(t.id) FROM projects p JOIN tasks t ON t.project_id=p.id WHERE p.name=?',('Buka Toko Bangunan',)).fetchone())" $db
if ($same) { throw "the update changed the data" }
"UPDATE KEEPS DATA"
. check\login.ps1
. check\bot.ps1
. check\bye.ps1

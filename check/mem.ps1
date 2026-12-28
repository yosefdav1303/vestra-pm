param([string]$New, [string]$Scenario, [int]$Rounds = 6, [int]$Per = 8)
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

Add-Type @"
using System; using System.Runtime.InteropServices;
public static class G {
  [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr p, uint f);
  private delegate bool Each(IntPtr w, IntPtr d);
  [DllImport("user32.dll")] private static extern bool EnumWindows(Each e, IntPtr d);
  [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
  public static int Windows(uint id) { var n = 0; EnumWindows((w, d) => { uint p; GetWindowThreadProcessId(w, out p); if (p == id) n++; return true; }, IntPtr.Zero); return n; }
}
"@
function Measure-App([string]$label) {
  $all = @(Get-Process Vestra); $m = $all | Sort-Object PrivateMemorySize64 -Descending | Select-Object -First 1
  $kids = (Get-CimInstance Win32_Process | Where-Object ParentProcessId -eq $m.Id | ForEach-Object Name) -join ","
  "MEM {0,-22} private {1,7:N1} MB  working {2,7:N1} MB  handles {3,5}  threads {4,3}  gdi {5,4}  user {6,4}  windows {7,3}  processes {8}  children [{9}]" -f $label, ($m.PrivateMemorySize64/1MB), ($m.WorkingSet64/1MB), $m.HandleCount, $m.Threads.Count, [G]::GetGuiResources($m.Handle, 0), [G]::GetGuiResources($m.Handle, 1), [G]::Windows([uint32]$m.Id), $all.Count, $kids
}
$script:fresh = $false
function Fresh { Press 820 22; $script:fresh = $true }
function Say-It([string]$words) {
  # The box of an empty chat stands in the middle of the page.
  Press 600 $(if ($script:fresh) { 430 } else { 632 }); $script:fresh = $false; [System.Windows.Forms.SendKeys]::SendWait($words); Start-Sleep -Milliseconds 300; [System.Windows.Forms.SendKeys]::SendWait("{ENTER}")
}
function Wait-Answer([string]$id, [int]$most) {
  foreach ($i in 1..($most * 4)) { if ((Test-Path asked.txt) -and ((Get-Content asked.txt -Raw -ErrorAction SilentlyContinue) -match "final $id ")) { break }; Start-Sleep -Milliseconds 250 }
  Start-Sleep -Milliseconds 900
}
Install $New
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
python check/seed.py $db check/answer.md; if ($LASTEXITCODE) { throw "seed" }
python -c "import sqlite3,sys,time; c=sqlite3.connect(sys.argv[1]); c.execute('DELETE FROM bot_runs'); [c.execute('INSERT INTO settings(key,value,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value',(k,v,int(time.time()))) for k,v in [('provider.kind','ollama'),('provider.name','Ollama'),('provider.model','fake'),('provider.url','http://127.0.0.1:11434'),('native.theme','dark')]]; c.commit()" $db
$env:MODEL_DELAY = "0.4"
$model = Start-Process python -ArgumentList "-u check/model2.py" -PassThru -RedirectStandardOutput model.txt -WindowStyle Hidden
$rounds = $Rounds; $per = $Per
if ($Scenario -eq "toggle") {
  Open "projects"
  function Toggle { Press 73 22; Press 110 118; Press 73 22; Press 110 72 }
  1..4 | ForEach-Object { Toggle }; Start-Sleep 45; Measure-App "warm"; Shot "toggle-start"
  foreach ($r in 1..$rounds) { 1..15 | ForEach-Object { Toggle }; Start-Sleep 25; Measure-App "after $($r * 15) opens" }
  Press 73 22; Press 110 118; Shot "toggle-bot"; Press 73 22; Press 110 72; Shot "toggle-end"
} elseif ($Scenario -eq "idle") {
  Open "assistant"; Start-Sleep 45; Measure-App "warm"
  foreach ($r in 1..$rounds) { Start-Sleep 90; Measure-App "idle $($r * 90) s" }
} else {
  Open "assistant"; $n = 0
  1..3 | ForEach-Object { $n++; Say-It "cari di web harga semen terbaru nomor $n"; Wait-Answer "$n" 20 }
  Shot "$Scenario-first"; Fresh; Start-Sleep 45; Measure-App "warm"
  foreach ($r in 1..$rounds) {
    foreach ($i in 1..$per) { $n++; if ($i % 8 -eq 1 -and $i -gt 1) { Fresh; Start-Sleep 1 } if ($Scenario -eq "search") { Say-It "cari di web harga semen terbaru nomor $n" } else { Say-It "tulis satu paragraf tentang kopi nomor $n" }; Wait-Answer "$n" 20 }
    if ($r -in 1, $rounds) { Shot "$Scenario-round-$r" }
    Fresh; Start-Sleep 25; Measure-App "after $($r * $per) asks"
  }
  Shot "$Scenario-end"
}
Start-Sleep 120; Measure-App "2 min later"
"alive $((Get-Process Vestra -ErrorAction SilentlyContinue | Measure-Object).Count)"
Stop-Vestra; Stop-Process -Id $model.Id -Force; Get-Content asked.txt -ErrorAction SilentlyContinue | Select-Object -Last 12

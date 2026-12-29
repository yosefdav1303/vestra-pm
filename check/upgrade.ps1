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
function Stop-Vestra {
  foreach($attempt in 1..5) {
    Get-Process Vestra -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 2
    if(-not (Get-Process Vestra -ErrorAction SilentlyContinue)){return}
  }
  throw "Vestra processes did not stop on isolated runner"
}
function Install([string]$setup) {
  $installer = Start-Process $setup -ArgumentList "/S" -Wait -PassThru; if ($installer.ExitCode -ne 0) { throw "installer exit $($installer.ExitCode)" }; Start-Sleep -Seconds 4; Stop-Vestra
  if (-not (Test-Path $script:app)) { throw "not installed" }
  "installed $script:app version $((Get-Item $script:app).VersionInfo.ProductVersion) sha $((Get-FileHash $script:app).Hash)"
}
$script:openCount=0
function Open([string]$page) {
  $script:openCount++
  $out="$PWD\open-$($script:openCount)-$page.txt"; $err="$PWD\open-$($script:openCount)-$page-error.txt"
  $when=Get-Date
  $p=Start-Process $script:app -ArgumentList $page -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
  $script:openedProcess=$p; $script:openOut=$out; $script:openErr=$err; $script:openWhen=$when
  Start-Sleep -Seconds 3
  try {
    # A legitimate single-instance handoff may close the launcher but leave the real main
    # window alive. Verify the actual visible window, not only the spawning PID.
    Place
    "Opened page '$page': launcher exited=$($p.HasExited), main=$([W]::Main())"
  } catch {
    "OPEN FAILED page=$page launcher exited=$($p.HasExited)"
    if($p.HasExited){"Launcher exit code=$($p.ExitCode)"}
    Get-Process Vestra -ErrorAction SilentlyContinue | Format-List Id,MainWindowTitle,StartTime
    [W]::All()
    Get-Content $out,$err -ErrorAction SilentlyContinue | Select-Object -First 80
    Get-WinEvent -FilterHashtable @{LogName="Application";StartTime=$when;Level=2} -ErrorAction SilentlyContinue | Select-Object -First 12 TimeCreated,ProviderName,Id,Message | Format-List
    throw
  }
}

# Exercise the normal on-screen navigation path; the direct Canvas CLI cold-start
# access violation is separately recorded on both old and candidate builds.
function Find-VisibleName([string[]]$names) {
  Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
  $ae=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
  foreach($name in $names) {
    $condition=[System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty,$name)
    $all=$ae.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)
    foreach($node in $all) {
      $q=$node.Current; $rect=$q.BoundingRectangle
      if(-not $q.IsOffscreen -and $rect.Width -gt 0 -and $rect.Height -gt 0) { return $node }
    }
  }
  return $null
}
function Click-Observed($node) {
  $q=$node.Current; $r=$q.BoundingRectangle
  "Click observed '$($q.Name)' at $r"
  [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2)) | Out-Null
  Start-Sleep -Milliseconds 350
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Seconds 3
}
function Navigate-Canvas {
  $canvas=Find-VisibleName @("Canvas","Kanvas")
  if(-not $canvas) {
    $work=Find-VisibleName @("Kerja","Work")
    if($work){Click-Observed $work}
    $canvas=Find-VisibleName @("Canvas","Kanvas")
  }
  if(-not $canvas) {
    $ae=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
    $ae.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -First 80
    throw "Canvas navigation control not found"
  }
  Click-Observed $canvas
  Start-Sleep -Seconds 5
  if([W]::Main() -eq [IntPtr]::Zero) {
    if($script:openedProcess.HasExited){"Navigation exit code=$($script:openedProcess.ExitCode)"}
    Get-Content $script:openOut,$script:openErr -ErrorAction SilentlyContinue | Select-Object -First 80
    Get-WinEvent -FilterHashtable @{LogName="Application";StartTime=$script:openWhen;Level=2} -ErrorAction SilentlyContinue | Select-Object -First 12 TimeCreated,ProviderName,Id,Message | Format-List
    throw "Actual Canvas navigation closed main window"
  }
  $ae=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
  $names=@($ae.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)|ForEach-Object {$_.Current.Name}|Where-Object {$_})
  "Canvas navigation visible labels: "+(($names|Select-Object -First 50)-join " | ")
}
function Notch([string]$name) {
  $w = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width
  $b = New-Object System.Drawing.Bitmap 700, 120; $g = [System.Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen([int]($w / 2) - 350, 0, 0, 0, $b.Size); $b.Save("$PWD\$name.jpg", [System.Drawing.Imaging.ImageFormat]::Jpeg); $g.Dispose(); $b.Dispose()
  "Screenshot saved: $name.jpg"
}
$script:askCount=0
function Ask([string]$words) {
  $script:askCount++
  Press 600 632; [System.Windows.Forms.SendKeys]::SendWait($words); Start-Sleep -Milliseconds 500
  Shot ("upgrade-input-"+$script:askCount)
  [System.Windows.Forms.SendKeys]::SendWait("{ENTER}"); Start-Sleep -Seconds 9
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

$env:VESTRA_LANG="id"
Install $OldSetup
$oldVersion=(Get-Item $app).VersionInfo.ProductVersion
if($oldVersion -notmatch '^0\.11\.0'){throw "Wrong old version"}
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
Check "seed"
Open "assistant"; Stop-Vestra
Open "home"; Navigate-Canvas; Shot "upgrade-old-canvas"; Stop-Vestra
Open "notes"; Shot "upgrade-old-notes"; Stop-Vestra
Check "before"
Install $NewSetup
$newVersion=(Get-Item $app).VersionInfo.ProductVersion
if($newVersion -notmatch '^0\.11\.1'){throw "Wrong candidate version"}
Open "assistant"; Check "after"; Stop-Vestra
Open "notes"; Shot "upgrade-new-notes"; Stop-Vestra; Check "notes_smoke"
Open "home"; Navigate-Canvas; Shot "upgrade-new-canvas"; Stop-Vestra; Check "canvas_smoke"
$workspace=Split-Path (Split-Path $db -Parent) -Parent
Move-Item $workspace "$PWD\upgrade-candidate-workspace"
Copy-Item "$PWD\upgrade-backup" $workspace -Recurse
Install $OldSetup
Open "assistant"; Stop-Vestra; Check "restored"
Open "home"; Navigate-Canvas; Shot "upgrade-restored-canvas"; Stop-Vestra; Check "restored"
"INSTALLED_CANVAS_NORMAL_NAVIGATION_UPGRADE_RESTORE_PASS original note/image/board and active/archived histories restored"

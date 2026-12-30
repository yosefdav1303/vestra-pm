# Runs the built app on a Windows desktop and photographs the screen while the pointer
# moves over the Notch, so its shape and hover behaviour are seen on Windows itself.
param([string]$Exe = "native\target\release\vestra-native.exe", [string]$Out = "shots")
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Mouse {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
  private delegate bool InspectWindow(IntPtr w, IntPtr data);
  [DllImport("user32.dll")] private static extern bool EnumWindows(InspectWindow inspect, IntPtr data);
  [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
  [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint msg, IntPtr wp, IntPtr lp);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int command);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect rect);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left, top, right, bottom; }
  public static IntPtr FindNotch(uint processId, int center) {
    var found = IntPtr.Zero;
    EnumWindows((w, data) => {
      GetWindowThreadProcessId(w, out uint owner);
      if (owner == processId && IsWindowVisible(w) && GetWindowRect(w, out Rect r)
          && r.top == 0 && r.bottom > 0 && r.left <= center && center < r.right) {
        found = w;
        return false;
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static void AlignMain(int right) {
    var w = FindWindow(null, "Vestra");
    Rect r;
    if (!GetWindowRect(w, out r) || !SetWindowPos(w, IntPtr.Zero, right - (r.right-r.left), 100, 0, 0, 1))
      throw new Exception("Cannot position the Vestra toolbar");
  }
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(P p);
  [StructLayout(LayoutKind.Sequential)] public struct P { public int X; public int Y; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr w, System.Text.StringBuilder s, int n);
  public static string Under(int x, int y) { var s = new System.Text.StringBuilder(256); GetWindowText(WindowFromPoint(new P { X = x, Y = y }), s, 256); return s.ToString(); }
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  public static void Click() {
    mouse_event(2, 0, 0, 0, UIntPtr.Zero);
    System.Threading.Thread.Sleep(120);
    mouse_event(4, 0, 0, 0, UIntPtr.Zero);
  }
}
"@
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
function Shot([string]$name) {
  $bitmap = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $graphics.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
  $bitmap.Save((Join-Path $Out "$name.png"))
  $graphics.Dispose(); $bitmap.Dispose()
}
function Burst([string]$name) {
  $area = New-Object System.Drawing.Rectangle ([int]($screen.Width / 2) - 400), 0, 800, 230
  $bitmap = New-Object System.Drawing.Bitmap $area.Width, $area.Height
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $graphics.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
  $bitmap.Save((Join-Path $Out "$name.png"))
  $graphics.Dispose(); $bitmap.Dispose()
}
function Point([int]$x, [int]$y, [int]$wait = 900) {
  [Mouse]::SetCursorPos($x, $y) | Out-Null
  Start-Sleep -Milliseconds $wait
}
$middle = [int]($screen.Width / 2)
function CheckNotch([string]$name, [bool]$visible) {
  # A cloaked HWND still reports itself as visible. Wait for the desktop to
  # composite the change from a single click before saving the screenshot.
  $timer = [System.Diagnostics.Stopwatch]::StartNew()
  do {
    $shot = [System.Drawing.Bitmap]::new(65, 1)
    $graphics = [System.Drawing.Graphics]::FromImage($shot)
    $graphics.CopyFromScreen(($middle - 32), 18, 0, 0, $shot.Size)
    $graphics.Dispose()
    $dark = 0
    foreach ($x in 0..64) {
      if ($shot.GetPixel($x, 0).GetBrightness() -lt 0.4) { $dark++ }
    }
    $shot.Dispose()
    if (($dark -gt 25) -eq $visible) { break }
    Start-Sleep -Milliseconds 150
  } while ($timer.Elapsed.TotalSeconds -lt 8)
  Shot $name
  "$name dark pixels = $dark" | Tee-Object -FilePath (Join-Path $Out "recovery.txt") -Append
  if (($dark -gt 25) -ne $visible) {
    throw "Unexpected Notch visibility in $name"
  }
}
function CheckToolbar {
  # The default window is wider than the CI desktop. Bring its right edge into view.
  $right = $screen.Width - 12
  [Mouse]::AlignMain($right)
  # The Notch button sits left of the theme button in the top bar.
  Point ($right - 270) 122
  CheckNotch "toolbar-start" $true
  [Mouse]::Click()
  Start-Sleep -Milliseconds 1200
  CheckNotch "toolbar-hidden" $false
  [Mouse]::Click()
  Start-Sleep -Milliseconds 1200
  CheckNotch "toolbar-shown" $true
  foreach ($action in "minimized", "closed") {
    $notch = [Mouse]::FindNotch($process.Id, $middle)
    if ($notch -eq [IntPtr]::Zero) { throw "Missing Notch window before $action" }
    if ($action -eq "minimized") {
      [Mouse]::ShowWindow($notch, 6) | Out-Null
    } else {
      [Mouse]::PostMessage($notch, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    }
    Start-Sleep -Milliseconds 1200
    CheckNotch "toolbar-$action" $false
    [Mouse]::Click()
    Start-Sleep -Milliseconds 2000
    CheckNotch "toolbar-restored-$action" $true
  }
}
$env:VESTRA_NOTCH_LOG = "1"
$env:RUNE_GPU_LOG = "1"
function Memory($process, $mode) {
  $process.Refresh()
  if ($process.HasExited) { throw "Vestra exited during $mode" }
  "$mode working set {0:N1} MiB, private bytes {1:N1} MiB" -f ($process.WorkingSet64 / 1MB), ($process.PrivateMemorySize64 / 1MB) |
    Tee-Object -FilePath (Join-Path $Out "memory.txt") -Append
}
if ($env:GITHUB_ACTIONS) {
  # These historical captures test hover, style, recovery and widgets, not the
  # morning schedule. Keep their synthetic default workspace deterministic;
  # windows-morning-brief.ps1 tests the enabled feature separately.
  $legacyDb = Join-Path $env:APPDATA "com.vestra.productivity\workspace\.vestra\workspace.db"
  if (Test-Path $legacyDb) {
    $disableBrief = @'
import json, sqlite3, sys, time
db=sqlite3.connect(sys.argv[1])
db.execute("INSERT INTO settings(key,value,updated_at) VALUES (?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",("native.morning-brief.config",json.dumps({"enabled":False}),int(time.time())))
db.commit()
'@
    python -c $disableBrief $legacyDb
    if ($LASTEXITCODE -ne 0) { throw "could not isolate legacy screenshot fixture" }
  }
  Point 200 600
  "Displays: $([System.Windows.Forms.Screen]::AllScreens.Count)" | Set-Content (Join-Path $Out "memory.txt")
  foreach ($renderer in @("GPU", "CPU")) {
    if ($renderer -eq "GPU") {
      $env:VESTRA_NOTCH_GPU = "1"; $env:VESTRA_NOTCH_CPU = $null
    } else {
      $env:VESTRA_NOTCH_GPU = $null; $env:VESTRA_NOTCH_CPU = "1"
    }
    $process = Start-Process $Exe -ArgumentList "--autostart" -PassThru -RedirectStandardError (Join-Path $Out "startup-$renderer.log")
    Start-Sleep -Seconds 15
    Memory $process "Notch only ($renderer)"
    Shot "startup-$renderer"
    Stop-Process -Id $process.Id
    $process.WaitForExit()
  }
  $env:VESTRA_NOTCH_GPU = $null
  $env:VESTRA_NOTCH_CPU = $null
}
$process = Start-Process $Exe -PassThru -RedirectStandardError (Join-Path $Out "notch.log")
Start-Sleep -Seconds 15
if ($process.HasExited) { throw "vestra-native exited with code $($process.ExitCode)" }
Point 200 600; Shot "01-idle"
# Move up without pausing on the pill, then repeat with a pause for the app underneath.
foreach ($depth in 34, 28, 22, 16, 10, 5, 0) {
  Point $middle $depth 40
  Burst ("01-approach-{0:d2}" -f $depth)
}
Point $middle 0 600; Shot "01-open"
Point 200 600 1200
# From below, as a pointer on its way to a browser tab would come.
Point $middle 120 300; Point $middle 60 300; Point $middle 20; Shot "02-from-below"
# Frame by frame while it opens from the top edge: the shape must never show as a box.
[Mouse]::SetCursorPos($middle, 0) | Out-Null
foreach ($frame in 1..12) { Burst ("03-opening-{0:d2}" -f $frame) }
Point $middle 0; Shot "03-top-edge"
Point $middle 80; Shot "04-inside-panel"
# The tab bar runs along the top of the panel; with Today open this is the Calendar tab.
Point ($middle + 7) 22 400; [Mouse]::Click(); Start-Sleep -Milliseconds 900; Shot "05-clicked-tab"
Point 200 600 1500; Shot "06-left"
if ($env:GITHUB_ACTIONS -and $process.MainWindowTitle -eq "Vestra" -and $process.CloseMainWindow()) {
  Start-Sleep -Seconds 15
  Memory $process "After closing Vestra"
  Shot "06-closed"
}
Stop-Process -Id $process.Id

# Each Notch setting in turn, on a workspace the old app left a project and a chat in.
$workspace = Join-Path $env:APPDATA "com.vestra.productivity\workspace"
function Setting([string]$style, [string]$size, [string]$behavior) {
  $code = @"
import sqlite3, sys, time
c = sqlite3.connect(sys.argv[1])
now = int(time.time())
for key, value in zip(('notch.style', 'notch.size', 'notch.behavior'), sys.argv[2:5]):
    c.execute('INSERT INTO settings(key, value, updated_at) VALUES (?, ?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value', (key, value, now))
if not c.execute('SELECT 1 FROM projects').fetchone():
    c.execute('INSERT INTO projects(name, created_at, updated_at) VALUES (?, ?, ?)', ('Old project', now, now))
c.commit()
"@
  python -c $code (Join-Path $workspace ".vestra\workspace.db") $style $size $behavior
  if ($LASTEXITCODE -ne 0) { throw "could not write the Notch settings" }
}
'{"chats":[{"id":1,"title":"Old chat","at":1,"messages":[{"id":1,"role":"user","text":"hi"},{"id":2,"role":"assistant","text":"hello from 0.6"}]}],"archived":[],"activeId":1,"folders":[]}' |
  Out-File -Encoding utf8NoBOM (Join-Path $workspace ".vestra\assistant-history.json")
$number = 7
foreach ($case in @(@("glass", "0.85", "always"), @("island", "1.2", "hide"), @("bar", "1.4", "dodge"), @("island", "1", "always"), @("bar", "1", "dodge"))) {
  Setting $case[0] $case[1] $case[2]
  $name = "{0}-{1}-{2}" -f $case[0], $case[1], $case[2]
  $process = Start-Process $Exe -PassThru -RedirectStandardError (Join-Path $Out "notch-$name.log")
  Start-Sleep -Seconds 12
  if ($process.HasExited) { throw "vestra-native exited with code $($process.ExitCode)" }
  Point 200 600; Shot ("{0:d2}-{1}-idle" -f $number, $name)
  if ($env:GITHUB_ACTIONS -and $number -eq 7) { CheckToolbar }
  Point $middle 120 300; Point $middle 60 300; Point $middle 20 1200; Shot ("{0:d2}-{1}-from-below" -f ($number + 1), $name)
  Point $middle 0 1200; Shot ("{0:d2}-{1}-top-edge" -f ($number + 2), $name)
  Point $middle 80 1200; Shot ("{0:d2}-{1}-inside" -f ($number + 3), $name)
  Point 200 600 4000; Shot ("{0:d2}-{1}-left" -f ($number + 4), $name)
  # Below the pill, inside the Notch window's frame: the click must reach the window behind.
  "{0}: under ({1}, 90) is '{2}'" -f $name, $middle, [Mouse]::Under($middle, 90) | Out-File -Append (Join-Path $Out "click-through.txt")
  $number += 5
  Stop-Process -Id $process.Id
  Start-Sleep -Seconds 2
}
# The desktop widgets, so their rounded corners are seen on Windows itself.
$code = @"
import json, sqlite3, sys, time
c = sqlite3.connect(sys.argv[1])
shown = json.dumps(['note', 'today', 'capture', 'focus', 'calendar', 'sprint'])
c.execute('INSERT INTO settings(key, value, updated_at) VALUES (?, ?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value', ('widgets.shown', shown, int(time.time())))
c.commit()
"@
python -c $code (Join-Path $workspace ".vestra\workspace.db")
if ($LASTEXITCODE -ne 0) { throw "could not switch the widgets on" }
$process = Start-Process $Exe -ArgumentList "--autostart" -PassThru -RedirectStandardError (Join-Path $Out "widgets.log")
Start-Sleep -Seconds 12
if ($process.HasExited) { throw "vestra-native exited with code $($process.ExitCode)" }
Point 200 600; Shot "32-widgets"
Stop-Process -Id $process.Id
"Screen: $($screen.Width)x$($screen.Height)" | Out-File (Join-Path $Out "info.txt")

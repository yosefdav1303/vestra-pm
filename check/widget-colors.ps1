param([string]$NewSetup)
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
  public static IntPtr Widget() {
    var found = IntPtr.Zero;
    EnumWindows((w,d) => { if (IsWindowVisible(w) && Ours(w) && Title(w) == "Vestra widget") { found = w; return false; } return true; }, IntPtr.Zero);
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


Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Read-Setting([string]$key) {
  python -c "import sqlite3,sys; q=sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',(sys.argv[2],)).fetchone(); print(q[0] if q else '')" $db $key
}
function Assert-Setting([string]$key,[string]$wanted) {
  $actual = Read-Setting $key
  if ($actual -ne $wanted) { throw "setting $key expected $wanted actual $actual" }
  "PASS: $key = $wanted"
}
function Click-Name([string]$name) {
  $root=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
  $found=$null
  foreach ($i in 1..8) {
    $nodes=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
    foreach ($node in $nodes) {
      if ($node.Current.Name -eq $name -and $node.Current.IsKeyboardFocusable -and -not $node.Current.IsOffscreen -and $node.Current.BoundingRectangle.Width -gt 0 -and ($name -ne "Focus" -or $node.Current.BoundingRectangle.Width -lt 70)) { $found=$node; break }
    }
    if ($found) { break }; Start-Sleep -Seconds 1
  }
  if (-not $found) { $nodes | ForEach-Object { try { "$($_.Current.Name) $($_.Current.ControlType.ProgrammaticName) $($_.Current.BoundingRectangle)" } catch {} } | Out-File -Encoding utf8 "$PWD\uia-failure.txt"; throw "UI control not found: $name" }
  $rect=$found.Current.BoundingRectangle
  "click $name : $rect"
  [W]::SetCursorPos([int]($rect.X+$rect.Width/2),[int]($rect.Y+$rect.Height/2)) | Out-Null
  Start-Sleep -Milliseconds 300
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 100; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Seconds 2
}
function Widget-Shot([string]$name) {
  $w=[W]::Widget()
  if ($w -eq [IntPtr]::Zero) { throw "widget did not open" }
  $rect=New-Object W+R; [W]::GetWindowRect($w,[ref]$rect) | Out-Null
  [W]::SetForegroundWindow($w) | Out-Null; Start-Sleep -Seconds 2
  $b=New-Object Drawing.Bitmap ($rect.r-$rect.l),($rect.b-$rect.t)
  $g=[Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($rect.l,$rect.t,0,0,$b.Size)
  $b.Save("$PWD\$name.png",[Drawing.Imaging.ImageFormat]::Png)
  $pixel=$b.GetPixel($b.Width-22, [int]($b.Height/2))
  if ($name -eq "widget-focus-blue" -and $pixel.B -le $pixel.R) { throw "blue frame is not blue: $pixel" }
  if ($name -eq "widget-focus-pink" -and $pixel.R -le $pixel.B) { throw "pink frame is not pink: $pixel" }
  $g.Dispose(); $b.Dispose()
  "Widget $name rect $($rect.l),$($rect.t),$($rect.r),$($rect.b) pixel $pixel"
  return "$($rect.l),$($rect.t),$($rect.r),$($rect.b)"
}
try {
  Install $NewSetup
  Open "home"
  Stop-Vestra
  python -c "import sqlite3,sys; db=sqlite3.connect(sys.argv[1]); db.executemany('INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,0)', [('native.onboarded','1'),('native.language','en'),('native.theme','dark'),('widgets.place.focus','15,15'),('widgets.on_top','true')]); db.commit()" $db
  Open "settings"
  Click-Name "Widgets"
  Shot "widget-settings-default"
  Click-Name "Focus: Widget color: Default"
  Shot "widget-color-expanded"
  Click-Name "Blue"
  Assert-Setting "widgets.color.focus" "blue"
  Shot "widget-settings-blue"
  Click-Name "Focus"
  Start-Sleep -Seconds 4
  $blue=@(Widget-Shot "widget-focus-blue")[-1]
  Place
  Click-Name "Focus: Widget color: Blue"
  Click-Name "Pink"
  Assert-Setting "widgets.color.focus" "pink"
  Start-Sleep -Seconds 7
  $pink=@(Widget-Shot "widget-focus-pink")[-1]
  if ($blue -ne $pink) { throw "Changing color moved or resized widget: $blue vs $pink" }
  if ((Get-FileHash widget-focus-blue.png).Hash -eq (Get-FileHash widget-focus-pink.png).Hash) { throw "open widget screenshot did not change" }
  Stop-Vestra
  Open "settings"
  Click-Name "Widgets"
  Assert-Setting "widgets.color.focus" "pink"
  Shot "widget-settings-restart"
  Click-Name "Focus: Widget color: Pink"
  Click-Name "Default"
  Assert-Setting "widgets.color.focus" "default"
  Start-Sleep -Seconds 6
  Widget-Shot "widget-focus-default"
  Place
  Click-Name "Focus"
  Assert-Setting "widgets.shown" "[]"
  Assert-Setting "widgets.on_top" "true"
  "PASS: color selected using real installed Settings, open widget updated, retained bounds, restart and reset."
} catch {
  Shot "widget-error"
  [W]::All()
  throw
} finally { Stop-Vestra }

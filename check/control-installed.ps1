param([string]$Setup)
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
  public static IntPtr Notch() {
    var found=IntPtr.Zero;
    EnumWindows((w,d)=>{ R r; if(IsWindowVisible(w)&&Ours(w)&&GetWindowRect(w,out r)&&r.t<=45&&r.b-r.t>20&&r.b-r.t<380&&r.r-r.l>80){found=w;return false;}return true;},IntPtr.Zero);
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


$script:askCount=0
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Dump-Controls([string]$label) {
  $win=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
  $all=$win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $all | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)" } | Set-Content "skill-controls-$label.txt"
  return $all
}
function Click-Rect($r) {
  Press ([int]($r.X+$r.Width/2-$script:x)) ([int]($r.Y+$r.Height/2-$script:y))
}
function Control([string]$name) {
  for($attempt=0; $attempt -lt 4; $attempt++) {
    $win=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
    $all=$win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
    $all | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)" } | Set-Content ("skill-controls-"+($name -replace '[^a-zA-Z0-9]','-')+".txt")
    $match=@($all | Where-Object { $_.Current.Name -eq $name -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 })
    if ($match.Count -gt 0) { return $match[0].Current.BoundingRectangle }
    # Setup's Create button may be below the viewport.
    [W]::SetCursorPos($script:x+700,$script:y+500) | Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966696,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 700
  }
  throw "no visible control named $name"
}
function Press-Name([string]$name) {
  $r=Control $name
  Press ([int]($r.X+$r.Width/2-$script:x)) ([int]($r.Y+$r.Height/2-$script:y))
}
function Right-Name([string]$name) {
  $r=Control $name
  [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2)) | Out-Null
  Start-Sleep -Milliseconds 250
  [W]::mouse_event(8,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 80
  [W]::mouse_event(16,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 800
}
function Notch-Decision([string]$name,[string]$key) {
    $condition=[System.Windows.Automation.Condition]::TrueCondition
    $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    for($attempt=1;$attempt -le 25;$attempt++){
      [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+1))|Out-Null
      Start-Sleep -Milliseconds 900
      $notch=[W]::Notch()
      if($notch -eq [IntPtr]::Zero){continue}
      $top=[System.Windows.Automation.AutomationElement]::FromHandle($notch)
      $all=$top.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)
      $all | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)" } | Set-Content ("skill-controls-notch-"+$name+".txt")
      $buttons=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and ($_.Current.AutomationId -eq $key -or ($_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button"))})
      if($buttons.Count -eq 1){
        $bmp=New-Object System.Drawing.Bitmap 750,220
        $g=[System.Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen([int]($screen.X+$screen.Width/2)-375,$screen.Y,0,0,$bmp.Size)
        $bmp.Save("$PWD\\skill-permission-notch-$name.jpg",[System.Drawing.Imaging.ImageFormat]::Jpeg);$g.Dispose();$bmp.Dispose()
        $r=$buttons[0].Current.BoundingRectangle
        [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null
        Start-Sleep -Milliseconds 450
        [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
        Start-Sleep -Seconds 4
        return
      }
    }
    [W]::All();throw ("real Notch "+$name+" control not found")
  }

function Check-Db([string]$phase) {
  python check/control-installed.py $db $phase
  if($LASTEXITCODE -ne 0){throw "control db oracle failed at $phase"}
}
function Profile([string]$bot) {
  # Real profile menu from the exact selected sidebar bot row (not title text).
  $key=if($bot -eq "Vestra"){"bot-0"}else{"bot-42"}
  $all=Dump-Controls ("control-profile-"+$key)
  $rows=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 20 -and ($_.Current.AutomationId -eq $key -or ($_.Current.Name -eq $bot -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button"))})
  if($rows.Count -ne 1){throw "exact sidebar bot row not found: $key"}
  $r=$rows[0].Current.BoundingRectangle
  [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null
  Start-Sleep -Milliseconds 250
  [W]::mouse_event(8,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[W]::mouse_event(16,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 800
  Press-Name "Bot settings"
  Start-Sleep -Seconds 2
}
function Press-ControlGate([string]$name,[string]$key) {
  for($i=1;$i -le 20;$i++){
    $all=Dump-Controls "control-$key-$i"
    $buttons=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and ($_.Current.AutomationId -eq $key -or ($_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button"))})
    if($buttons.Count -gt 0){
      $r=$buttons[0].Current.BoundingRectangle
      if($r.Y -ge $script:y -and $r.Y+$r.Height -le $script:y+680){Shot "control-before-$key";Click-Rect $r;return}
    }
    [W]::SetCursorPos($script:x+850,$script:y+525)|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
  }
  throw "actual control missing $key"
}
$env:VESTRA_LANG="en"
Install $Setup
Start-Process $app -ArgumentList assistant; Start-Sleep -Seconds 10; Stop-Vestra
Check-Db "seed"
try {
  Open "assistant"; Check-Db "default"; Shot "control-fresh"
  Profile "Vestra"
  Press-ControlGate "Enable control safety beta" "bot-control-enable"
  Check-Db "bot0-on"; Shot "control-bot0-on"
  # The actual control at the top of the opened Notch records a redacted Stop click.
  Notch-Decision "Emergency stop computer control" "notch-control-stop"
  Check-Db "stop"; Place
  Press-ControlGate "Disable computer control" "bot-control-disable"
  Check-Db "bot0-off"
  Stop-Vestra;Open "assistant"
  Profile "Synthetic control bot"
  Press-ControlGate "Enable control safety beta" "bot-control-enable"
  Check-Db "bot42-on"; Shot "control-bot42-on"
  Stop-Vestra;Open "assistant"
  Check-Db "restart"
  Profile "Synthetic control bot"
  Press-ControlGate "Disable computer control" "bot-control-disable"
  Check-Db "finish"
  Shot "control-finish"
  "PASS exact installed safety substrate: default off; bot-scoped opt-in/revoke; Notch Stop click; restart persistence; zero actuator events."
} finally { Stop-Vestra }

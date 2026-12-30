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
$script:askCount=0
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Dump-Controls([string]$label) {
  $win=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
  $all=$win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $all | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)" } | Set-Content "controls-$label.txt"
  return $all
}
function Ask([string]$words) {
  $script:askCount++
  $all=Dump-Controls ("before-"+$script:askCount)
  $edit=@($all | Where-Object { $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Edit -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Height -gt 8 -and $_.Current.BoundingRectangle.Width -gt 40 } | Sort-Object { $_.Current.BoundingRectangle.Y } -Descending)
  if($edit.Count -gt 0) {
    $box=$edit[0].Current.BoundingRectangle
    "Composer edit name=$($edit[0].Current.Name) rect=$box"
    Press ([int]($box.X + $box.Width/2 - $script:x)) ([int]($box.Y + $box.Height/2 - $script:y))
  } else { Press 600 632 }
  [System.Windows.Forms.SendKeys]::SendWait($words); Start-Sleep -Milliseconds 500
  Shot ("upgrade-input-"+$script:askCount)
  [System.Windows.Forms.SendKeys]::SendWait("{ENTER}"); Start-Sleep -Seconds 9
  Shot ("upgrade-sent-"+$script:askCount)
  $null=Dump-Controls ("sent-"+$script:askCount)
}


function Wait-Phase([string]$name) {
  $deadline=(Get-Date).AddSeconds(60)
  while(-not (Select-String -Path model.txt -Pattern ("^"+$name+"$") -Quiet)) {
    if((Get-Date)-gt $deadline){throw "missing provider phase $name"}
    Start-Sleep -Seconds 1
  }
}

function Click-Named([string]$pattern) {
  $all=Dump-Controls "click-$($pattern -replace '[^a-zA-Z0-9]','-')"
  $found=@($all | Where-Object { $_.Current.Name -match $pattern -and $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Height -gt 8 })
  if($found.Count -eq 0) { return $false }
  $box=$found[0].Current.BoundingRectangle
  Press ([int]($box.X+$box.Width/2-$script:x)) ([int]($box.Y+$box.Height/2-$script:y))
  return $true
}
function Scroll-Profile {
  [W]::SetCursorPos($script:x+840,$script:y+500) | Out-Null
  [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 700
}

function Visible-Named([string]$pattern,[string]$label) {
  $all=Dump-Controls $label
  $found=@($all | Where-Object { $_.Current.Name -match $pattern -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Height -gt 4 -and $_.Current.BoundingRectangle.Width -gt 4 })
  return ($found.Count -gt 0)
}
$env:VESTRA_LANG="en"
Install $NewSetup
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
python check/active-retest-seed.py $db seed
if($LASTEXITCODE -ne 0){throw "synthetic historical fixture seed failed"}
try {
  Open "assistant"
  if(-not (Click-Named "^(Bot settings|Pengaturan bot)$")){
    if(-not (Click-Named "^(About Vestra|Tentang Vestra|About this bot|Tentang bot ini)$")){throw "About Vestra panel button not found"}
    if(-not (Click-Named "^(Bot settings|Pengaturan bot)$")){throw "Bot settings button not found"}
  }
  $selected=$false
  foreach($i in 1..12){
    Shot "active-profile-$i"
    if(Click-Named "^(Skill|Keahlian): Synthetic independent formatting$"){$selected=$true;break}
    Scroll-Profile
  }
  if(-not $selected){throw "synthetic managed skill not selectable"}
  $shown=$false
  foreach($i in 1..12){
    Shot "active-retest-detail-$i"
    if(Visible-Named "Active skill retest evidence or reviewer is unavailable or has changed|Bukti uji ulang skill aktif" "active-detail-$i") {
      if(Visible-Named "Run independent retest .API charges may apply." "active-run-control-$i"){throw "unauthorized active retest launch exposed"}
      $shown=$true;break
    }
    Scroll-Profile
  }
  if(-not $shown){throw "active retest consent/evidence gate not visible on actual installed skill detail"}
  python check/active-retest-seed.py $db verify
  if($LASTEXITCODE -ne 0){throw "active version or no-attempt invariant failed"}
  Stop-Vestra
  Open "assistant"
  python check/active-retest-seed.py $db verify
  if($LASTEXITCODE -ne 0){throw "active version changed after restart"}
  Shot "active-retest-restart"
  "INSTALLED_ACTIVE_RETEST_WITHOUT_AUTHORIZATION_PASS"
} finally {Stop-Vestra}

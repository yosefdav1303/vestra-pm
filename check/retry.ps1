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
function Ask([string]$words) {
  $script:askCount++
  $selected=$null
  try {
    Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
    $ae=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
    $condition=[System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Edit)
    $edits=$ae.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)
    $candidates=@()
    foreach($edit in $edits) {
      $q=$edit.Current; $rect=$q.BoundingRectangle
      "Edit name='$($q.Name)' id='$($q.AutomationId)' rect=$rect enabled=$($q.IsEnabled)"
      if($q.IsEnabled -and -not $q.IsOffscreen -and $rect.Width -gt 100 -and $rect.Y -gt ($script:y+320)) { $candidates+=@{el=$edit;rect=$rect} }
    }
    $selected=$candidates | Sort-Object -Property { $_.rect.Y } -Descending | Select-Object -First 1
    if($selected) { $selected.el.SetFocus(); "Using observed composer edit rectangle $($selected.rect)" }
  } catch { $selected=$null; "UIA composer discovery unavailable: $($_.Exception.Message)" }
  if(-not $selected) { "Fallback client composer position"; Press 600 632 }
  [System.Windows.Forms.SendKeys]::SendWait($words); Start-Sleep -Milliseconds 500
  Shot ("upgrade-retry-input-"+$script:askCount)
  [System.Windows.Forms.SendKeys]::SendWait("{ENTER}"); Start-Sleep -Seconds 9
  Shot ("upgrade-retry-after-"+$script:askCount)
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
Install $NewSetup
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
Check "seed"
$model=Start-Process python -ArgumentList "check/upgrade-model.py" -PassThru -RedirectStandardOutput model.txt -RedirectStandardError modelerr.txt -WindowStyle Hidden
function RetryCheck([string]$phase,[string]$prompt="") {
  python check/retry.py $db $phase $prompt
  if($LASTEXITCODE -ne 0){throw "Retry assertion failed: $phase"}
}
# The routine card's actual Run now button is the direct user entry point. Typed
# natural language asks may go through the model, so they are not used as a retry surrogate.
function Press-Run {
  Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
  $ae=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
  $condition=[System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty,"Jalankan sekarang")
  $buttons=$ae.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)
  $found=$null
  foreach($b in $buttons) { $q=$b.Current; if(-not $q.IsOffscreen -and $q.BoundingRectangle.Width -gt 0 -and $q.BoundingRectangle.Height -gt 0){$found=$b;break} }
  if(-not $found){throw "Actual routine Run now button missing"}
  $rect=$found.Current.BoundingRectangle
  "Run now button observed at $rect enabled=$($found.Current.IsEnabled)"
  [W]::SetCursorPos([int]($rect.X+$rect.Width/2),[int]($rect.Y+$rect.Height/2)) | Out-Null
  Start-Sleep -Milliseconds 350
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Seconds 2
}
function Has-BusyBanner {
  Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
  $ae=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
  $all=$ae.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  foreach($node in $all) {
    try { $name=$node.Current.Name; if($name -like "*Tunggu hingga selesai sebelum mencoba lagi*"){return $true} } catch {}
  }
  return $false
}
function Wait-Banner([bool]$expected) {
  foreach($n in 1..15) {
    $have=Has-BusyBanner
    if($have -eq $expected) { "Observed busy banner: $have"; return }
    Start-Sleep -Seconds 1
  }
  throw "Expected busy banner $expected but saw $have"
}
try {
  Open "assistant"
  Ask "tolong buat uat retry itu untukku"; RetryCheck "pending"
  Ask "ya aktifkan"; RetryCheck "scheduled"
  Press-Run; Wait-Banner $true; RetryCheck "first"; Shot "upgrade-retry-first"
  Press-Run; Wait-Banner $true; RetryCheck "second"; Shot "upgrade-retry-second"
  Press-Run; Wait-Banner $true; RetryCheck "third"; Shot "upgrade-retry-busy"
  Wait-Report 1 180
  Wait-Banner $false; RetryCheck "done"; Shot "upgrade-retry-done"
  Stop-Vestra
  if($model -and -not $model.HasExited){Stop-Process -Id $model.Id -Force}
  $reportCalls=@(Get-Content model.txt | Where-Object { $_ -match "^\d\d:\d\d:\d\d report " }).Count
  if($reportCalls -ne 1){throw "Expected exactly one synthetic provider report call; found $reportCalls"}
  "INSTALLED_ROUTINE_RETRY_UAT_PASS one report, one provider call, no stale banner"
} finally {
  Stop-Vestra
  if($model -and -not $model.HasExited){Stop-Process -Id $model.Id -Force}
  Get-Content model.txt,modelerr.txt | Select-Object -First 80
}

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
function Install([string]$installerPath) {
  $installer = Start-Process $installerPath -ArgumentList "/S" -Wait -PassThru; if ($installer.ExitCode -ne 0) { throw "installer exit $($installer.ExitCode)" }; Start-Sleep -Seconds 4; Stop-Vestra
  if (-not (Test-Path $script:app)) { throw "not installed" }
  "installed $script:app version $((Get-Item $script:app).VersionInfo.ProductVersion) sha $((Get-FileHash $script:app).Hash)"
}
function Open([string]$page) {
  $p = Start-Process $script:app -ArgumentList $page -PassThru; Start-Sleep -Seconds 9
  if ($p.HasExited) { throw "Vestra closed by itself" }
  Place
}


$script:askCount=0
function Ask([string]$words) {
  $script:askCount++
  Press 600 632
  $env:ACTION_UAT_TEXT=$words
  & powershell.exe -NoProfile -STA -Command 'Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::SetText($env:ACTION_UAT_TEXT)'
  if ($LASTEXITCODE -ne 0) { throw "could not set synthetic clipboard" }
  [System.Windows.Forms.SendKeys]::SendWait("^v"); Start-Sleep -Milliseconds 700
  Shot ("brd-input-"+$script:askCount)
  [System.Windows.Forms.SendKeys]::SendWait("{ENTER}"); Start-Sleep -Seconds 9
}
function Check([string]$phase) {
  & python check/brd-review.py $db $phase
  if ($LASTEXITCODE -ne 0) { throw "DB assertion failed: $phase" }
}
function Wait-Turn([string]$needle, [int]$most) {
  $from=Get-Date
  while (((Get-Date)-$from).TotalSeconds -lt $most) {
    [int]$found=python -c "import json,sqlite3,sys; r=sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',('native.chats',)).fetchone(); print(int(bool(r) and any(not mine and sys.argv[2] in words for c in json.loads(r[0])['chats'] for mine,words in c['turns'])))" $db $needle
    if ($found -eq 1) { Start-Sleep -Seconds 3; return }
    Start-Sleep -Seconds 2
  }
  throw "Timed out waiting for synthetic reply: $needle"
}
function Wait-Draft([string]$title,[int]$most) {
  $from=Get-Date
  while (((Get-Date)-$from).TotalSeconds -lt $most) {
    [int]$found=python -c "import json,sqlite3,sys; r=sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',('native.chats',)).fetchone(); print(int(bool(r) and any(d['title']==sys.argv[2] and d['state']=='Waiting' for c in json.loads(r[0])['chats'] for d in c.get('deeds',[]))))" $db $title
    if ($found -eq 1) { Start-Sleep -Seconds 3; return }
    Start-Sleep -Seconds 2
  }
  throw "Timed out waiting for draft $title"
}
function Click-Text([string]$pattern,[string]$label) {
  # Screenshot + OS-native OCR, no model or external service. Require an exact visible label.
  Shot ("brd-before-"+$label)
  $path=(Resolve-Path ("brd-before-"+$label+".jpg")).Path
  $json=& powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File check/brd-ocr.ps1 -Path $path -Pattern $pattern
  if ($LASTEXITCODE -ne 0 -or -not $json) { throw "Could not locate visible $label by OCR (no click made): $json" }
  $pos=$json | ConvertFrom-Json
  if ($pos.x -lt 1 -or $pos.x -gt 999 -or $pos.y -lt 1 -or $pos.y -gt 679) { throw "OCR match outside client: $json" }
  "OCR visible exact label $label position $json"
  Press ([int]$pos.x) ([int]$pos.y)
  Start-Sleep -Seconds 4
  Shot ("brd-after-"+$label)
}

$env:VESTRA_LANG="en"
Install $Setup
$version=(Get-Item $app).VersionInfo.ProductVersion
if ($version -notmatch '^0\.11\.1') { throw "unexpected candidate version $version" }
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
Check "seed"
$model=Start-Process python -ArgumentList "check/brd-model.py" -PassThru -RedirectStandardOutput brd-model.txt -RedirectStandardError brd-modelerr.txt -WindowStyle Hidden
try {
  Start-Sleep -Seconds 3
  if ($model.HasExited) { throw "synthetic provider did not start" }
  Open "assistant"; Shot "brd-initial"
  Ask "oke suruh"
  Wait-Draft "UAT synthetic BRD" 120
  Check "before_approval"; Shot "brd-draft"
  Click-Text "(?i)(?:approve\s+and\s+save|setujui\s+dan\s+simpan)" "approve"
  Check "after_approval"
  Stop-Vestra; Open "assistant"; Check "approved_restart"; Shot "brd-approved-restart"
  Ask "mana dokumennya"
  Check "export"; Shot "brd-export"
  Stop-Vestra; Open "assistant"
  Ask "Buat BRD untuk project Launch UAT_CANCEL"
  Ask "iya"
  Check "queue_waiting"
  Wait-Draft "UAT canceled BRD" 120
  Check "queue_paused"; Shot "brd-cancel-draft"
  Stop-Vestra; Open "assistant"; Check "pending_restart"; Shot "brd-pending-restart"
  Click-Text "(?i)(?:cancel|batal)" "cancel"
  Check "after_cancel"
  Stop-Vestra; Open "assistant"; Check "final_restart"; Shot "brd-final-restart"
  "INSTALLED_BRD_REVIEW_UAT_PASS exact project note, review, export, cancellation, queued yes and restart"
  # Separate synthetic crash-state simulations, never real application data.
  Stop-Vestra; Check "simulate_precommit"; Open "assistant"; Check "precommit_reopen"; Shot "brd-sim-precommit"
  Stop-Vestra; Check "simulate_postcommit"; Open "assistant"; Check "postcommit_reopen"; Shot "brd-sim-postcommit"
  Ask "mana dokumennya"; Check "postcommit_export_blocked"; Shot "brd-sim-export-blocked"
  "SIMULATED_CRASH_STATES_CHECKED no replay, postcommit receipt reconciliation limitation"
} finally {
  Shot "brd-last"
  Stop-Vestra
  if ($model -and -not $model.HasExited) { Stop-Process -Id $model.Id -Force }
  Get-Content brd-model.txt,brd-modelerr.txt,brd-provider.jsonl -ErrorAction SilentlyContinue | Select-Object -First 60
}

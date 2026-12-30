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



Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Controls([string]$label){
 $win=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
 $all=$win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
 $all|ForEach-Object{"$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)"}|Set-Content "m1-controls-$label.txt"
 return $all
}
function Composer {
 $all=Controls "composer"
 $edit=@($all|Where-Object{$_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Edit -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Height -gt 8 -and $_.Current.BoundingRectangle.Width -gt 40}|Sort-Object{$_.Current.BoundingRectangle.Y} -Descending)
 if($edit.Count -gt 0){
  $box=$edit[0].Current.BoundingRectangle
  Press ([int]($box.X+$box.Width/2-$script:x)) ([int]($box.Y+$box.Height/2-$script:y))
 }else{Press 600 632}
}
function Press-Control([string]$label){
 $all=Controls "button"
 $matches=@($all|Where-Object{$_.Current.Name -eq $label -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 5 -and $_.Current.BoundingRectangle.Height -gt 5})
 if($matches.Count -ne 1){throw "Expected one accessible $label button, got $($matches.Count)"}
 $box=$matches[0].Current.BoundingRectangle;$cx=[int]($box.X+$box.Width/2-$script:x);$cy=[int]($box.Y+$box.Height/2-$script:y)
 "Accessible control $label at $cx,$cy rect $box"
 if($cx -lt 0 -or $cx -gt 999 -or $cy -lt 0 -or $cy -gt 679){throw "Control $label outside visible client; scroll first"}
 Press $cx $cy
}
$script:askCount=0

function Ask([string]$words) {
  $script:askCount++
  Composer
  $env:ACTION_UAT_TEXT=$words
  & powershell.exe -NoProfile -STA -Command 'Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::SetText($env:ACTION_UAT_TEXT)'
  if ($LASTEXITCODE -ne 0) { throw "could not set synthetic clipboard" }
  [System.Windows.Forms.SendKeys]::SendWait("^v"); Start-Sleep -Milliseconds 700
  Shot ("m1-input-"+$script:askCount)
  [System.Windows.Forms.SendKeys]::SendWait("{ENTER}"); Start-Sleep -Seconds 9
}
function Check([string]$phase) {
  & python check/m1-review.py $db $phase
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
  Check "inspect"; throw "Timed out waiting for draft $title"
}
function Click-Text([string]$pattern,[string]$label) {
  # Screenshot + OS-native OCR, no model or external service. Require an exact visible label.
  Shot ("m1-before-"+$label)
  $path=(Resolve-Path ("m1-before-"+$label+".jpg")).Path
  $json=& powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File check/m1-ocr.ps1 -Path $path -Pattern $pattern
  if ($LASTEXITCODE -ne 0 -or -not $json) { throw "Could not locate visible $label by OCR (no click made): $json" }
  $pos=$json | ConvertFrom-Json
  if ($pos.x -lt 1 -or $pos.x -gt 999 -or $pos.y -lt 1 -or $pos.y -gt 679) { throw "OCR match outside client: $json" }
  "OCR visible exact label $label position $json"
  Press ([int]$pos.x) ([int]$pos.y)
  Start-Sleep -Seconds 4
  Shot ("m1-after-"+$label)
}




function Click-Approval([string]$label){
 $pattern="(?i)(?:approve\s+this\s+action|setujui\s+tindakan)"
 try { Click-Text $pattern $label; return } catch { "Approval not in current viewport; scrolling to the visible card" }
 [W]::SetCursorPos($script:x+700,$script:y+430)|Out-Null
 for($i=0;$i -lt 30;$i++){[W]::mouse_event(0x0800,0,0,4294967176,[UIntPtr]::Zero);Start-Sleep -Milliseconds 40}
 Start-Sleep -Seconds 2
 Click-Text $pattern $label
}
function Attach([string]$name) {
  Press-Control "Files and tools"
  Shot "m1-plus-menu"
  try { Press-Control "From computer"; Shot "m1-after-from-computer" } catch { Click-Text "(?i)From\s+(?:computer|cornputer)" "from-computer" }
  Start-Sleep -Seconds 3
  $env:M1_ATTACH=(Resolve-Path ("m1-fixtures/"+$name)).Path
  & powershell.exe -NoProfile -STA -Command 'Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::SetText($env:M1_ATTACH)'
  if($LASTEXITCODE -ne 0){throw "Synthetic attachment path clipboard failed"}
  [System.Windows.Forms.SendKeys]::SendWait("%n");Start-Sleep -Milliseconds 300
  [System.Windows.Forms.SendKeys]::SendWait("^v");Start-Sleep -Milliseconds 300
  [System.Windows.Forms.SendKeys]::SendWait("{ENTER}");Start-Sleep -Seconds 3
  Shot ("m1-attach-"+$name.Replace(".","-"))
  $image=(Resolve-Path ("m1-attach-"+$name.Replace(".","-")+".jpg")).Path
  $all=& powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File check/m1-ocr.ps1 -Path $image -Pattern "__ALL__"
  "Attachment screenshot OCR: " + ($all -join " | ")
  $visibleName=[regex]::Escape($name).Replace("\.","[.\-\s]")
  if(($all -join " ") -notmatch $visibleName){throw "Attachment chip not verified for $name"}
}


function Scroll-Note([int]$steps){
 [W]::SetCursorPos($script:x+650,$script:y+440)|Out-Null
 for($i=0;$i -lt $steps;$i++){[W]::mouse_event(0x0800,0,0,4294967176,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80}
 Start-Sleep -Seconds 1
}
function Click-NoteButton([string]$label,[string]$pattern,[string]$tag){
 for($i=0;$i -lt 6;$i++){
  try { Click-Text $pattern $tag; return } catch { "OCR button not visible: $label (attempt $i)" }
  try { Press-Control $label; Shot ("m1-after-"+$tag); return } catch { "Accessible button not in viewport: $label" }
  Scroll-Note 4
 }
 throw "Could not find visible note button $label"
}
function Visible-Text([string]$name){
 Shot $name | Out-Host
 $image=(Resolve-Path ($name+".jpg")).Path
 $ocr=& powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File check/m1-ocr.ps1 -Path $image -Pattern "__ALL__"
 return [string]($ocr -join " ")
}
function Wait-NoteInserted{
 for($i=0;$i -lt 10;$i++){
  [int]$found=python -c "import sqlite3,sys; r=sqlite3.connect(sys.argv[1]).execute('SELECT body FROM notes WHERE title=?',('Calc UAT',)).fetchone(); print(int(bool(r) and 'Total Revenue = 220' in r[0]))" $db
  if($found -eq 1){return}
  Start-Sleep -Seconds 1
 }
 "Post-Accept visible note OCR: "+(Visible-Text "m1-note-accept-no-save")
 throw "Actual Note Accept did not persist the result"
}
$env:VESTRA_LANG="en"
Install $Setup
Start-Process $app;Start-Sleep -Seconds 12;Stop-Vestra
Check "seed"
try {
 Open "notes";Shot "m1-note-list"
 $screen=(Resolve-Path "m1-note-list.jpg").Path
 $ocr=& powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File check/m1-ocr.ps1 -Path $screen -Pattern "__ALL__"
 "Note screenshot OCR: " + ($ocr -join " | ")
 if(($ocr -join " ") -notmatch "Original note content"){
   try { Press-Control "Calc UAT" } catch { Click-Text "(?i)Calc\s+UAT" "note-open" }
 }
 # The content/Revenue/Cost in the visible note prove exact fixture already selected.
 Shot "m1-note-open"
 $all=Controls "note-table"
 $cells=@($all|Where-Object{$_.Current.Name -eq "Table cell" -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 5})
 if($cells.Count -gt 0){$box=$cells[0].Current.BoundingRectangle;Rest ([int]($box.X+$box.Width/2-$script:x)) ([int]($box.Y+$box.Height/2-$script:y))}
 else{Rest 650 280}
 Click-NoteButton "Calculate" "(?i)(?:Calculate|Hitung)" "note-calculate"
 Click-NoteButton "Preview calculation" "(?i)(?:Preview\s+calculation|Pratinjau\s+hitungan)" "note-preview";Check "note_before"
 $preview=[string](Visible-Text "m1-note-preview-visible");"Preview OCR: "+$preview
 if($preview -notmatch "220"){Scroll-Note 4;$preview=[string](Visible-Text "m1-note-preview-visible-scrolled");"Preview OCR scrolled: "+$preview}
 if($preview -notmatch "220"){throw "Actual preview result 220 not visible"}
 Click-NoteButton "Calculated by Local Engine: method" "(?i)(?:Dihitung\s+Engine\s+Lokal:?\s+metode|Calculated\s+by\s+Local\s+Engine:?\s+method)" "note-method"
 Click-NoteButton "Accept: insert result into note" "(?i)Accept.*insert\s+result\s+into\s+note" "note-accept"
 Wait-NoteInserted;Check "note_after";Shot "m1-note-accepted-before-restart"
 Stop-Vestra;Open "notes";Check "note_after";Shot "m1-note-persisted"
 Click-NoteButton "Calculated by Local Engine: saved snapshot" "(?i)Calculated\s+by\s+Local\s+Engine:?\s+saved\s+snapshot" "note-saved-method"
 Shot "m1-note-saved-method"
 "INSTALLED_NOTES_M1_UAT_PASS"
} finally {
 Shot "m1-notes-last"
 Stop-Vestra
}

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
  [DllImport("user32.dll")] private static extern IntPtr WindowFromPoint(P p);
  public static uint PidAt(int x, int y) { P p = new P { x=x, y=y }; uint pid; GetWindowThreadProcessId(WindowFromPoint(p), out pid); return pid; }
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
}
"@
$script:x = 0; $script:y = 0; $script:width=1000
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
  [W]::SetWindowPos($w, [IntPtr]::Zero, 12, 56, ($script:width + $dw), 680 + $dh, 0) | Out-Null
  [W]::SetForegroundWindow($w) | Out-Null
  Start-Sleep -Milliseconds 900
  $p = New-Object W+P; [W]::ClientToScreen($w, [ref]$p) | Out-Null; [W]::GetClientRect($w, [ref]$c) | Out-Null
  $script:x = $p.x; $script:y = $p.y
  if($c.r -ne $script:width -or $c.b -ne 680){throw "Actual client size mismatch"}
  "client $($c.r)x$($c.b) at $($p.x),$($p.y)"
}
function Press([int]$a, [int]$b) {
  [W]::SetCursorPos($script:x + $a, $script:y + $b) | Out-Null; Start-Sleep -Milliseconds 400
  [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 1100
}
function Rest([int]$a, [int]$b) { [W]::SetCursorPos($script:x + $a, $script:y + $b) | Out-Null; Start-Sleep -Milliseconds 900 }
function Shot([string]$name) {
  $b = New-Object System.Drawing.Bitmap $script:width, 680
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
function Press-Control([string]$label,[string]$exactId=""){
 $all=Controls "button"
 $matches=@($all|Where-Object{$_.Current.Name -eq $label -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 5 -and $_.Current.BoundingRectangle.Height -gt 5})
 if($exactId){$matches=@($matches|Where-Object{$_.Current.AutomationId -eq $exactId -and $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button})}
 if($matches.Count -gt 1){$matches=@($matches|Where-Object{$_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button})}
 if($matches.Count -ne 1){throw "Expected one accessible $label button, got $($matches.Count)"}
 $box=$matches[0].Current.BoundingRectangle;$cx=[int]($box.X+$box.Width/2-$script:x);$cy=[int]($box.Y+$box.Height/2-$script:y)
 "Accessible control $label at $cx,$cy rect $box"
 if($cx -lt 0 -or $cx -gt 999 -or $cy -lt 0 -or $cy -gt 679){throw "Control $label outside visible client; scroll first"}
 Press $cx $cy
}
function Press-Key([string]$key,[int]$tries=12){
 for($attempt=0;$attempt -lt $tries;$attempt++){
  $all=Controls ("key-"+$key)
  $hits=@($all|Where-Object{$_.Current.AutomationId -eq $key -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 5 -and $_.Current.BoundingRectangle.Height -gt 5})
  if($hits.Count -eq 1){
   $box=$hits[0].Current.BoundingRectangle
   $cx=[int]($box.X+$box.Width/2-$script:x);$cy=[int]($box.Y+$box.Height/2-$script:y)
   if($cx -gt 0 -and $cx -lt 999 -and $cy -gt 0 -and $cy -lt 679){
    "Exact physical UIA key $key name $($hits[0].Current.Name) at $cx,$cy rect $box"
    Press $cx $cy;return
   }
  }
  Scroll-Note 5
 }
 throw "Exact visible key $key unavailable; no blind click"
}

$script:askCount=0; $script:chatKey="native.chats"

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

# Contextual navigation is submitted through the real visible composer, never
# by setting a mode or clicking an obsolete rail control. Only this entry is new.
function Context-Exact([string]$key,[string]$phase){
 $all=Controls $phase
 $nodes=@($all|Where-Object{$_.Current.AutomationId -eq $key -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 5 -and $_.Current.BoundingRectangle.Height -gt 5})
 if($nodes.Count -ne 1){throw "Expected unique exact visible $key for $phase"}
 $r=$nodes[0].Current.BoundingRectangle
 $x=[int]($r.X+$r.Width/2);$y=[int]($r.Y+$r.Height/2)
 $main=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
 if($x -lt $script:x -or $x -ge $script:x+$script:width -or $y -lt $script:y -or $y -ge $script:y+680 -or [W]::PidAt($x,$y) -ne [uint32]$main.Current.ProcessId){throw "Exact contextual control outside installed client or obscured: $key"}
 return $nodes[0]
}
function Context-Click([string]$key,[string]$phase){
 $node=Context-Exact $key $phase
 $r=$node.Current.BoundingRectangle
 Press ([int]($r.X+$r.Width/2-$script:x)) ([int]($r.Y+$r.Height/2-$script:y))
}
function Context-ProviderCount { return @(Get-Content m1-provider.jsonl -ErrorAction SilentlyContinue).Count }
function Context-Snapshot([string]$path) {
 python check/m363-context.py snapshot $db $path
 if($LASTEXITCODE -ne 0){throw "Context snapshot failed"}
}
function Open-Context([string]$kind,[string]$language="en"){
 $all=Controls "context-origin"
 if(@($all|Where-Object{$_.Current.AutomationId -eq "bot-context-close" -and -not $_.Current.IsOffscreen}).Count){throw "Context command requires the real chat composer; Back first"}
 $node=Context-Exact "chat-input" "context-composer"
 $main=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
 $headers=@($all|Where-Object{$_.Current.AutomationId -eq "bot-panel-toggle" -and -not $_.Current.IsOffscreen})
 if($headers.Count -ne 1){throw "Exact bot header unavailable"}
 $bot=if($headers[0].Current.Name -match "^About Finance QA$"){100}elseif($headers[0].Current.Name -match "^About Vestra$"){0}else{throw "Unexpected active bot header: $($headers[0].Current.Name)"}
 $cmd=if($kind -eq "tasks"){if($language -eq "id"){"tampilkan daftar tugas"}else{"show my tasks"}}elseif($kind -eq "make"){if($language -eq "id"){"tampilkan hasil yang dibuat"}else{"show my outputs"}}else{throw "Unknown context kind"}
 $provider=Context-ProviderCount
 Context-Snapshot "m363-context-before.json"
 Context-Click "chat-input" "context-input-click"
 $focused=[System.Windows.Automation.AutomationElement]::FocusedElement
 if($focused.Current.ProcessId -ne $main.Current.ProcessId -or $focused.Current.ControlType -ne [System.Windows.Automation.ControlType]::Edit){throw "Actual chat edit did not receive focus"}
 $env:ACTION_UAT_TEXT=$cmd
 & powershell.exe -NoProfile -STA -Command 'Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::SetText($env:ACTION_UAT_TEXT)'
 if($LASTEXITCODE -ne 0){throw "Context clipboard failed"}
 [System.Windows.Forms.SendKeys]::SendWait("^a");[System.Windows.Forms.SendKeys]::SendWait("^v");Start-Sleep -Milliseconds 500
 Shot "m363-context-input-$kind-$language"
 [System.Windows.Forms.SendKeys]::SendWait("{ENTER}");Start-Sleep -Seconds 2
 $null=Context-Exact "bot-context-close" "context-open-$kind"
 if($kind -eq "tasks"){$null=Context-Exact "m2-task-create" "context-tasks-created"}
 Context-Snapshot "m363-context-open.json"
 python check/m363-context.py compare m363-context-before.json m363-context-open.json $bot $kind $cmd
 if($LASTEXITCODE -ne 0){throw "Context changed persisted history or business objects"}
 if((Context-ProviderCount) -ne $provider){throw "Local context accessed provider"}
 "EXACT_CONTEXT_OPEN kind=$kind bot=$bot language=$language no-provider"
}
function Close-Context {
 Context-Snapshot "m363-context-pre-back.json"
 $provider=Context-ProviderCount
 Context-Click "bot-context-close" "context-back"
 $null=Context-Exact "chat-input" "context-return-composer"
 Context-Snapshot "m363-context-post-back.json"
 python check/m363-context.py identical m363-context-pre-back.json m363-context-post-back.json
 if($LASTEXITCODE -ne 0 -or (Context-ProviderCount) -ne $provider){throw "Back changed persisted history/context data"}
 "EXACT_CONTEXT_BACK_SAME_CHAT_PASS"
}
function Assert-ContextRail([bool]$narrow) {
 if($narrow){Context-Click "bot-menu" "context-narrow-menu"}
 $null=Context-Exact "bot-0" "context-rail-default-visible"
 $null=Context-Exact "bot-group-open" "context-rail-group-visible"
 $all=Controls "context-rail-absence"
 $removed=@($all|Where-Object{$_.Current.AutomationId -in @("bot-m2-tasks","bot-m2-make")})
 if($removed.Count){throw "Permanent Tasks/Make rail returned"}
 Shot "m363-context-rail-$($script:width)"
 if($narrow){Context-Click "bot-menu-close" "context-narrow-close"}
 $null=Context-Exact "chat-input" "context-rail-return"
}

function Check([string]$phase) {
  & python check/m363-review.py $db $phase
  if ($LASTEXITCODE -ne 0) { throw "DB assertion failed: $phase" }
}
function Wait-Turn([string]$needle, [int]$most) {
  $from=Get-Date
  while (((Get-Date)-$from).TotalSeconds -lt $most) {
    [int]$found=python -c "import json,sqlite3,sys; r=sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',(sys.argv[3],)).fetchone(); print(int(bool(r) and any(not mine and sys.argv[2] in words for c in json.loads(r[0])['chats'] for mine,words in c['turns'])))" $db $needle $script:chatKey
    if ($found -eq 1) { Start-Sleep -Seconds 3; return }
    Start-Sleep -Seconds 2
  }
  throw "Timed out waiting for synthetic reply: $needle"
}
function Wait-Draft([string]$title,[int]$most) {
  $from=Get-Date
  while (((Get-Date)-$from).TotalSeconds -lt $most) {
    [int]$found=python -c "import json,sqlite3,sys; r=sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',(sys.argv[3],)).fetchone(); print(int(bool(r) and any(d['title']==sys.argv[2] and d['state']=='Waiting' for c in json.loads(r[0])['chats'] for d in c.get('deeds',[]))))" $db $title $script:chatKey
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





function Click-Choice([string]$pattern,[string]$label) {
 for($attempt=0;$attempt -lt 25;$attempt++){
  try { Click-Text $pattern "$label-$attempt"; return } catch { "Waiting for exact visible $label, scrolling: $attempt" }
  [W]::SetCursorPos($script:x+700,$script:y+430)|Out-Null
  for($i=0;$i -lt 16;$i++){[W]::mouse_event(0x0800,0,0,4294967176,[UIntPtr]::Zero);Start-Sleep -Milliseconds 35}
  Start-Sleep -Milliseconds 800
 }
 throw "Exact visible $label never found; no click"
}
function Click-Approval([string]$label){ Click-Choice "(?i)(?:approve\s+this\s+action|setujui\s+tindakan)" $label }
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
  $visibleName=[regex]::Escape($name).Replace("\.","[.\-\s]").Replace("_","[_\-\s]")
  if(($all -join " ") -notmatch $visibleName){throw "Attachment chip not verified for $name"}
}


function Review-Visible([string]$label,[string]$head,[string]$tail){
 $all=Controls "review-$label"
 $raw=Get-Content "m1-controls-review-$label.txt" -Raw
 if($raw.Contains($head) -and $raw.Contains($tail)){
  $missing=@(4..520 | Where-Object {$_%4 -eq 0 -and -not $raw.Contains(("F"+($_+1)+":"))})
  if($missing.Count -eq 0){"All 130 exact changed cell labels available in UIA review"}else{throw "Full review lacks $($missing.Count) changed cell labels in UIA"}
  "FULL REVIEW UIA TEXT PASS: $head ... $tail"
 }else{
  "UIA does not expose complete review; checking visible screenshot by scroll"
  $headFound=$false;$tailFound=$false
  [W]::SetCursorPos($script:x+700,$script:y+430)|Out-Null
  for($i=0;$i -lt 300;$i++){
   if($i%3 -eq 0){
    Shot ("m6-review-$label-$i")|Out-Host
    $v=[string]((& powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File check/m1-ocr.ps1 -Path (Resolve-Path "m6-review-$label-$i.jpg").Path -Pattern "__ALL__") -join " ")
    if($v -match [regex]::Escape($head)){ $headFound=$true }
    if($v -match "F52[1lI]"){ $tailFound=$true }
    if($headFound -and $tailFound){break}
   }
   [W]::mouse_event(0x0800,0,0,120,[UIntPtr]::Zero); Start-Sleep -Milliseconds 100
  }
  if(-not($headFound -and $tailFound)){throw "review head/tail not verified in actual UI: $headFound/$tailFound"}
 }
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

function Wait-Provider([string]$kind,[int]$most) {
 $start=Get-Date
 while(((Get-Date)-$start).TotalSeconds -lt $most){
  if(Test-Path m1-provider.jsonl){
    $found=@(Get-Content m1-provider.jsonl | ForEach-Object {$_|ConvertFrom-Json} | Where-Object {$_.kind -eq $kind})
    if($found.Count -gt 0){return}
  }
  Start-Sleep -Seconds 1
 }
 throw "Local fixture provider did not receive $kind"
}
function Wait-Calc([string]$title,[int]$most) {
 $from=Get-Date
 while(((Get-Date)-$from).TotalSeconds -lt $most){
  [int]$found=python -c "import json,sqlite3,sys; r=sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',(sys.argv[3],)).fetchone(); print(int(bool(r) and any(d['title']==sys.argv[2] and d['state']=='Done' and d['kind']=='Calculation' for c in json.loads(r[0])['chats'] for d in c.get('deeds',[]))))" $db $title $script:chatKey
  if($found -eq 1){Start-Sleep -Seconds 2;return}
  Start-Sleep -Seconds 2
 }
 Check "inspect";throw "No calculation receipt $title"
}
function Stop-Reply {
 try {Press-Control "Stop"} catch {Press-Control "Hentikan"}
 Shot "m425-stopped-shaped"
 Start-Sleep -Seconds 30
}

function Set-Field([string]$value,[int]$index){
 $all=Controls "tasks-fields"
 $fields=@($all|Where-Object{$_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Edit -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.X -gt ($script:x+280) -and $_.Current.BoundingRectangle.Width -gt 50 -and $_.Current.BoundingRectangle.Height -gt 8}|Sort-Object{$_.Current.BoundingRectangle.Y})
 if($fields.Count -lt 2){throw "Task title/deadline fields not visible: $($fields.Count)"}
 $box=$fields[$index].Current.BoundingRectangle
 Press ([int]($box.X+$box.Width/2-$script:x)) ([int]($box.Y+$box.Height/2-$script:y))
 $env:ACTION_UAT_TEXT=$value
 & powershell.exe -NoProfile -STA -Command 'Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::SetText($env:ACTION_UAT_TEXT)'
 [System.Windows.Forms.SendKeys]::SendWait("^a");[System.Windows.Forms.SendKeys]::SendWait("^v");Start-Sleep -Milliseconds 500
}
function Press-MainLast([string]$label){
 $all=Controls "main-$label"
 $matches=@($all|Where-Object{$_.Current.Name -eq $label -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.X -gt ($script:x+280) -and $_.Current.BoundingRectangle.Width -gt 5 -and $_.Current.BoundingRectangle.Height -gt 5}|Sort-Object{$_.Current.BoundingRectangle.Y} -Descending)
 if($matches.Count -lt 1){throw "No visible main control $label"}
 $box=$matches[0].Current.BoundingRectangle;$cx=[int]($box.X+$box.Width/2-$script:x);$cy=[int]($box.Y+$box.Height/2-$script:y)
 if($cx -lt 0 -or $cx -gt 999 -or $cy -lt 0 -or $cy -gt 679){throw "Main control $label outside visible client"}
 Press $cx $cy
}

function Shot-Desktop([string]$name){
 $rect=[System.Windows.Forms.SystemInformation]::VirtualScreen
 $b=New-Object System.Drawing.Bitmap $rect.Width,$rect.Height
 $g=[System.Drawing.Graphics]::FromImage($b);$g.CopyFromScreen($rect.X,$rect.Y,0,0,$b.Size)
 $b.Save("$PWD\$name.jpg",[System.Drawing.Imaging.ImageFormat]::Jpeg);$g.Dispose();$b.Dispose()
}
function Click-Approval-Notch([string]$botName="Vestra",[int]$receipt=1,[string]$filePattern="journal_fixed.xlsx") {
 # Actual OCR exact-approval click, then inspect transient native Notch UIA
 # without the usual 4s wait that would expire a five-second completion.
 for($attempt=0;$attempt -lt 25;$attempt++){
  Shot "m363-before-notch-approval-$receipt-$attempt"|Out-Host
  $path=(Resolve-Path "m363-before-notch-approval-$receipt-$attempt.jpg").Path
  $json=& powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File check/m1-ocr.ps1 -Path $path -Pattern "(?i)(?:approve\s+this\s+action|setujui\s+tindakan)"
  if($LASTEXITCODE -eq 0 -and $json){
   $pos=$json|ConvertFrom-Json
   if($pos.x -gt 0 -and $pos.x -lt 999 -and $pos.y -gt 0 -and $pos.y -lt 679){
    # No normal 1.1s post-click wait: react to the earliest actual completed Make label.
    $approvalAt=Get-Date
    [W]::SetCursorPos($script:x+[int]$pos.x,$script:y+[int]$pos.y)|Out-Null
    Start-Sleep -Milliseconds 70;[W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 60;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
    $clicked=$false
    for($try=0;$try -lt 30;$try++){
     try {
      $desktop=[System.Windows.Automation.AutomationElement]::RootElement
      $windows=$desktop.FindAll([System.Windows.Automation.TreeScope]::Children,[System.Windows.Automation.Condition]::TrueCondition)
      foreach($win in $windows){
       if($win.Current.NativeWindowHandle -eq [W]::Main().ToInt32()){continue}
       if($win.Current.ProcessId -notin @(Get-Process Vestra -ErrorAction SilentlyContinue|ForEach-Object Id)){continue}
       $els=$win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
       $hits=@($els|Where-Object{$_.Current.Name -match ("(?i)"+[regex]::Escape($botName)+".*Make") -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 5 -and $_.Current.BoundingRectangle.Height -gt 5})
       if($hits.Count -eq 1){
        $box=$hits[0].Current.BoundingRectangle
        "Actual Notch completion: $($hits[0].Current.Name) $box after $([int]((Get-Date)-$approvalAt).TotalMilliseconds) ms from approval pointer"
        Shot-Desktop "m363-notch-before-click-$receipt"
        [W]::SetCursorPos([int]($box.X+$box.Width/2),[int]($box.Y+$box.Height/2))|Out-Null
        Start-Sleep -Milliseconds 45;[W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
        $clicked=$true;break
       }
      }
     }catch{"Notch accessibility lookup: $_"}
     if($clicked){break};Start-Sleep -Milliseconds 50
    }
    Start-Sleep -Seconds 3
    if($clicked){
     Place;Shot "m363-notch-exact-item-$receipt";Shot-Desktop "m363-notch-after-click-$receipt"
     $all=Controls "notch-result-$receipt"
     $raw=Get-Content "m1-controls-notch-result-$receipt.txt" -Raw
     $exactKey="make-preview-"+$receipt
     # Receipt details can be below a long preview; selected source details and
     # actual preview data are created only for an already-selected exact item.
     $selected=($raw -match ("(?i)"+[regex]::Escape($exactKey))) -and ($raw -match $filePattern) -and ($raw -match "(?i)Scope:\s*Workspace.*Source:\s*bot\s+#") -and ($raw -match "(?i)Vestra XLSX extract|PowerPoint.*slides|slides")
     if($selected){ "NOTCH_PHYSICAL_EXACT_ITEM_PASS $receipt";Set-Content "m363-notch-$receipt.txt" "PASS";return $true}
     "NOTCH_PHYSICAL_CLICKED_BUT_ITEM_UNVERIFIED $receipt";Set-Content "m363-notch-$receipt.txt" "UNVERIFIED";return $false
    }
    "NOTCH_PHYSICAL_NOT_VERIFIED $receipt";Set-Content "m363-notch-$receipt.txt" "UNVERIFIED";return $false
   }
  }
  Scroll-Note 16
 }
 throw "Approval not found; no click made"
}
function Verify-Preview([string]$tag,[string]$pattern){
 Shot $tag|Out-Host
 $all=Controls $tag
 $raw=Get-Content "m1-controls-$tag.txt" -Raw
 if($raw -match $pattern){"UIA_ACTUAL_PREVIEW_CONTENT_PASS $tag";return}
 $ocr=Visible-Text "$tag-ocr"
 if($ocr -match $pattern){"PREVIEW_OCR_CONTENT $tag";return}
 throw "Actual preview content not verified for $tag"
}
function Assert-Screen([string]$name,[string]$pattern){
 Shot $name|Out-Host
 $all=Controls $name
 # Physical screenshots may OCR long filenames poorly; use exact visible
 # native accessibility text as an independent proof. Do not match hidden UI.
 $actual=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 5 -and $_.Current.BoundingRectangle.Height -gt 5}|ForEach-Object{$_.Current.Name}) -join " "
 "Visible $name UIA: $actual"
 if($actual -match $pattern){return}
 $ocr=Visible-Text "$name-ocr"
 "Visible $name OCR: $ocr"
 if($ocr -notmatch $pattern){throw "Expected actual visible evidence $pattern in $name"}
}
$env:VESTRA_LANG="en"
Install $Setup
Start-Process $app;Start-Sleep -Seconds 12;Stop-Vestra
Check "seed"
$model=Start-Process python -ArgumentList "check/m363-model.py" -PassThru -RedirectStandardOutput m1-model.txt -RedirectStandardError m1-modelerr.txt -WindowStyle Hidden
try {
 Start-Sleep -Seconds 3
 if($model.HasExited){throw "Local synthetic provider failed"}
 Open "assistant";Shot "m363-initial"
 Attach "journal.xlsx";Ask "benerin file excel ini";Wait-Draft "journal.xlsx" 90;Check "before"
 Click-Choice "(?i)(?:\bcancel\b|\bbatal\b)" "cancel-xlsx";Check "cancel"
 Attach "journal.xlsx";Ask "benerin file excel ini";Wait-Draft "journal.xlsx" 90;Check "before"
 Click-Approval-Notch | Out-Host
 Check "xlsx"
 Stop-Vestra;Open "assistant";Check "xlsx"
 Assert-ContextRail $false
 Attach "journal.xlsx";Open-Context "make";Close-Context
 $null=Context-Exact "chat-detach-0" "context-draft-survived"
 $draftNodes=Controls "context-draft-after-back"
 if(-not @($draftNodes|Where-Object{$_.Current.Name -eq "journal.xlsx" -and -not $_.Current.IsOffscreen}).Count){throw "Exact staged journal attachment label did not survive contextual Back"}
 Context-Click "chat-detach-0" "context-detach-after-check"
 $script:width=760;Place;Assert-ContextRail $true
 Open-Context "tasks" "id";Close-Context
 Open-Context "make" "id";Close-Context
 $script:width=1000;Place
 "EXACT_470_WIDE_NARROW_DRAFT_CONTEXT_PASS"
 Open-Context "make";Assert-Screen "m363-make" "(?i)journal.*fixed.*xlsx"
 Press-Control "Preview";Verify-Preview "m363-make-preview" "(?i)Vestra XLSX extract|Jurnal_Kas_Q4_2026";Check "xlsx"
 Press-Control "Source chat";Check "source_chat";Shot "m363-source-chat"
 Open-Context "make"
 Press-Control "Open Folder";Start-Sleep -Seconds 2
 try {
  $folderShell=New-Object -ComObject Shell.Application
  $target=(Resolve-Path "m1-fixtures").Path
  $matches=@($folderShell.Windows()|Where-Object {try{ $_.Document.Folder.Self.Path -eq $target }catch{$false}})
  if($matches.Count -eq 1){ "OPEN_FOLDER_VERIFIED $target";Set-Content m363-folder.txt "PASS";$matches[0].Quit() }
  else{ "OPEN_FOLDER_UI_UNVERIFIED";Set-Content m363-folder.txt "UNVERIFIED" }
 }catch{"OPEN_FOLDER_UI_UNVERIFIED $_";Set-Content m363-folder.txt "UNVERIFIED"}
 [W]::SetForegroundWindow([W]::Main())|Out-Null;Start-Sleep -Milliseconds 500
 Press-Control "Export";Start-Sleep -Seconds 2
 $env:ACTION_UAT_TEXT=(Join-Path $PWD "m1-fixtures\exported.xlsx")
 if(Test-Path -LiteralPath $env:ACTION_UAT_TEXT){throw "Expected fresh output destination already exists"}
 # Actual Windows Save As owned dialog must receive the physical filename input.
 # Alt+N was not reliable on this runner and left the existing source name selected.
 $saveOriginalClientX=$script:x; $saveOriginalClientY=$script:y
 $main=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
 $saveDialogOwnerPid=$main.Current.ProcessId
 $root=[System.Windows.Automation.AutomationElement]::RootElement
 $deadline=(Get-Date).AddSeconds(15);$dialogs=@()
 do {
   $dialogs=@($root.FindAll([System.Windows.Automation.TreeScope]::Children,[System.Windows.Automation.Condition]::TrueCondition)|Where-Object{$_.Current.ProcessId -eq $saveDialogOwnerPid -and $_.Current.Name -eq 'Save As' -and -not $_.Current.IsOffscreen})
   if(-not $dialogs.Count){$dialogs=@($main.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)|Where-Object{$_.Current.ProcessId -eq $saveDialogOwnerPid -and $_.Current.Name -eq 'Save As' -and $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Window -and -not $_.Current.IsOffscreen})}
   if($dialogs.Count -eq 1){break}
   Start-Sleep -Milliseconds 200
 }while((Get-Date) -lt $deadline)
 if($dialogs.Count -ne 1){Shot "m363-export-save-dialog-missing";throw "Exact owned Save As dialog not available"}
 $saveDialog=$dialogs[0]
 $owned=@($saveDialog.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition))
 $owned|ForEach-Object{"$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.IsOffscreen) $($_.Current.BoundingRectangle)"}|Set-Content "m363-export-save-controls.txt"
 $hostField=@($owned|Where-Object{$_.Current.AutomationId -eq 'FileNameControlHost' -and $_.Current.Name -eq 'File name:' -and -not $_.Current.IsOffscreen})
 if($hostField.Count -ne 1){Shot "m363-export-file-name-missing";throw "Exact native filename host missing"}
 $field=@($hostField[0].FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)|Where-Object{$_.Current.AutomationId -eq '1001' -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 3 -and $_.Current.BoundingRectangle.Height -gt 3})
 if($field.Count -ne 1){Shot "m363-export-file-name-missing";throw "Exact native filename pane missing within verified host"}
 $r=$field[0].Current.BoundingRectangle;$dialogX=[int]($r.X+$r.Width/2);$dialogY=[int]($r.Y+$r.Height/2)
 if([W]::PidAt($dialogX,$dialogY) -ne [uint32]$saveDialogOwnerPid){throw "Save As filename field is not owned by exact installed Vestra"}
 [W]::SetCursorPos($dialogX,$dialogY)|Out-Null;Start-Sleep -Milliseconds 200;[W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 300
 & powershell.exe -NoProfile -STA -Command 'Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::SetText($env:ACTION_UAT_TEXT)'
 if($LASTEXITCODE -ne 0){throw "Synthetic output clipboard failed"}
 [System.Windows.Forms.SendKeys]::SendWait("^a");Start-Sleep -Milliseconds 100
 [System.Windows.Forms.SendKeys]::SendWait("^v");Start-Sleep -Milliseconds 500
 $focused=[System.Windows.Automation.AutomationElement]::FocusedElement
 if($focused.Current.ProcessId -ne $saveDialogOwnerPid){throw "Save As filename focus not owned by exact Vestra"}
 $seen=@($hostField[0].FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)|Where-Object{$_.Current.AutomationId -eq '1001' -and -not $_.Current.IsOffscreen})
 if($seen.Count -ne 1){throw "Exact filename pane disappeared after physical edit"}
 $value=$null
 $entered=$seen[0].Current.Name
 if($seen[0].TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$value)){$entered=$value.Current.Value}
 if($entered -cne $env:ACTION_UAT_TEXT){Shot "m363-export-filename-unverified";throw "Physical Save As filename value did not match exact fresh output: $entered"}
 "Actual native Save As filename value verified: $entered"
 Shot "m363-export-filename"
 $save=@($owned|Where-Object{$_.Current.Name -eq 'Save' -and $_.Current.AutomationId -eq '1' -and -not $_.Current.IsOffscreen})
 if($save.Count -ne 1){throw "Exact owned Save button not available"}
 $r=$save[0].Current.BoundingRectangle;$dialogX=[int]($r.X+$r.Width/2);$dialogY=[int]($r.Y+$r.Height/2)
 if([W]::PidAt($dialogX,$dialogY) -ne [uint32]$saveDialogOwnerPid){throw "Save button obscured"}
 [W]::SetCursorPos($dialogX,$dialogY)|Out-Null;Start-Sleep -Milliseconds 180;[W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 for($i=0;$i -lt 12 -and -not(Test-Path -LiteralPath $env:ACTION_UAT_TEXT);$i++){Start-Sleep -Milliseconds 500}
 if(-not(Test-Path -LiteralPath $env:ACTION_UAT_TEXT)){Shot "m363-export-save-missing";throw "No exact output after actual Save; never approve overwrite"}
 Check "export"
 if($script:x -ne $saveOriginalClientX -or $script:y -ne $saveOriginalClientY){throw "Save As changed script client origin"}
 $saveOriginCheck=New-Object W+P
 if(-not [W]::ClientToScreen([W]::Main(),[ref]$saveOriginCheck)){throw "Could not verify actual client origin after Save As"}
 if($saveOriginCheck.x -ne $saveOriginalClientX -or $saveOriginCheck.y -ne $saveOriginalClientY){throw "Actual client origin moved after Save As; no Delete click"}
 "Save As preserved original client origin: $saveOriginalClientX,$saveOriginalClientY"
 Press-Control "Delete output";Check "xlsx";Shot "m363-delete-preview"
 try {Press-Control "Cancel"} catch {Click-Choice "(?i)(?:\bcancel\b|\bbatal\b)" "cancel-delete"};Check "xlsx"
 Press-Control "Delete output";Check "xlsx";Press-Control "Confirm removal";Check "deleted";Shot "m363-deleted"
 Stop-Vestra;Open "assistant";Check "deleted"
 Open-Context "tasks";Shot "m363-tasks"
 Set-Field "Synthetic owned task" 0;Set-Field "2027-01-15" 1
 Press-MainLast "Finance QA";Press-Control "Create task";Check "task_created";Shot "m363-task-created"
 Press-MainLast "Done";Check "task_done";Shot "m363-task-done"
 Stop-Vestra;Open "assistant";Check "task_done";Open-Context "tasks";Shot "m363-task-persisted"
 Stop-Vestra;Open "assistant"
 Open-Context "make";Press-Control "XLSX";Assert-Screen "m363-incompatible-filter-before" "(?i)No committed outputs yet"
 Close-Context
 try{Press-Control "Finance QA"}catch{Click-Text "(?i)Finance\s+QA" "finance-bot"}
 $script:chatKey="native.chats.bot.100"
 Attach "sales.xlsx";Ask "Buatkan presentasi PPTX forecast penjualan dari Excel ini";Wait-Draft "Sales forecast" 120
 Check "chart_waiting";Click-Choice "(?i)(?:\bcancel\b|\bbatal\b)" "cancel-pptx";Check "chart_cancel"
 Attach "sales.xlsx";Ask "Buatkan presentasi PPTX forecast penjualan dari Excel ini";Wait-Draft "Sales forecast" 120
 Check "chart_waiting";Click-Approval-Notch "Finance QA" 2 "(?i)\.pptx" | Out-Host;Check "pptx"
 Stop-Vestra;Open "assistant"
 try{Press-Control "Finance QA"}catch{Click-Text "(?i)Finance\s+QA" "finance-bot-word"}
 $script:chatKey="native.chats.bot.100"
 Attach "sales.xlsx";Ask "Buatkan laporan DOCX forecast penjualan dan grafik dari Excel ini";Wait-Draft "Sales forecast" 120
 Check "docx_waiting";Click-Approval "approve-docx";Check "docx"
 Stop-Vestra;Open "assistant";Check "docx"
 Open-Context "make";Press-Control "PPTX";Assert-Screen "m363-pptx-filter" "(?i)\.pptx"
 Press-Control "Preview";Verify-Preview "m363-pptx-preview" "(?i)slides"
 Press-Control "Source chat";Assert-Screen "m363-pptx-source-chat" "(?i)Sales forecast";Check "chart_source_chat"
 Open-Context "make";Press-Control "DOCX";Assert-Screen "m363-docx-filter" "(?i)\.docx"
 Press-Control "Preview";Verify-Preview "m363-docx-preview" "(?i)image from verified output|Penjualan";Check "docx"
 Stop-Vestra;Open "assistant"
 try{Press-Control "Finance QA"}catch{Click-Text "(?i)Finance\s+QA" "finance-bot-report"}
 $script:chatKey="native.chats.bot.100"
 Ask "Explain this fictional A to B process in chat only. Do not create a file or change workspace. M363_COMM_ONLY."
 Wait-Turn "M363_SYNTHETIC_REPORT" 90;Check "comm_before";Shot "m363-chat-markdown-flow"
 try { Press-MainLast "Markdown" } catch { Click-Choice "(?i)\bMarkdown\b" "save-markdown" }
 Check "markdown";Shot "m363-markdown-created"
 try { Press-MainLast "Markdown" } catch { Click-Choice "(?i)\bMarkdown\b" "repeat-markdown" }
 Check "markdown"
 try { Press-MainLast "Open in Canvas" } catch { Click-Choice "(?i)Open\s+in\s+Canvas" "open-editable-canvas" }
 Check "canvas";Shot "m363-canvas-open"
 Stop-Vestra;Open "assistant";Check "canvas"
 Open-Context "make";Press-Control "Markdown";Assert-Screen "m363-markdown-filter" "(?i)\.md"
 Press-Control "Preview";Verify-Preview "m363-markdown-preview" "(?i)This is a fictional local QA process"
 Press-Control "Canvas";Assert-Screen "m363-canvas-filter" "(?i)Flow:\s*Start"
 Press-Control "Preview";Verify-Preview "m363-canvas-preview" "(?i)editable items|Start|End";Check "canvas"
 Press-Control "Open";Assert-Screen "m363-open-exact-canvas" "(?i)Flow:\s*Start|Start.*End";Check "canvas"
 foreach($id in 1,2){
  if((Get-Content "m363-notch-$id.txt" -Raw).Trim() -ne "PASS"){throw "Physical exact Make Notch target $id was not verified"}
 }
 "EXACT_363_GALLERY_TASKS_NOTCH_UAT_PASS"
 # Installed routine -> Needs review acceptance using a real local task report,
 # not a fabricated DB report. Set a future daily time, then manually run exact saved routine.
 Stop-Vestra;Open "assistant";$script:chatKey="native.chats"
 Open-Context "tasks";Set-Field "Overdue synthetic routine invoice" 0;Set-Field "2025-01-01" 1;Press-Control "Create task";Check "routine_before"
 $providerBefore=@(Get-Content m1-provider.jsonl -ErrorAction SilentlyContinue).Count
 if($providerBefore -lt 1){throw "Expected earlier synthetic chat provider calls"}
 Press-Key "bot-0";Press-Key "bot-panel-toggle";Press-Key "panel-add"
 # Actual built-in local-report instruction, through the native form rather than
 # natural-language model dispatch. No provider is needed for this host routine.
 Press-Key "routine-what"
 $env:ACTION_UAT_TEXT="Show my tasks for today"
 & powershell.exe -NoProfile -STA -Command 'Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::SetText($env:ACTION_UAT_TEXT)'
 [System.Windows.Forms.SendKeys]::SendWait("^a");[System.Windows.Forms.SendKeys]::SendWait("^v");Start-Sleep -Milliseconds 400
 Press-Key "routine-time"
 $env:ACTION_UAT_TEXT="23:59"
 & powershell.exe -NoProfile -STA -Command 'Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::SetText($env:ACTION_UAT_TEXT)'
 [System.Windows.Forms.SendKeys]::SendWait("^a");[System.Windows.Forms.SendKeys]::SendWait("^v");Start-Sleep -Milliseconds 400
 Press-Key "routine-web-off";Shot "m363-routine-form"
 Press-Key "routine-continue";Shot "m363-routine-before-approve";Check "routine_before"
 Press-Key "bot-confirm";Check "routine_job"
 $job=[int](python -c "import sqlite3,sys;print(sqlite3.connect(sys.argv[1]).execute('SELECT id FROM bot_jobs').fetchone()[0])" $db)
 if($job -lt 1){throw "Missing actual job id"}
 Press-Key "bot-panel-toggle";Press-Key "panel-settings";Press-Key "bot-routines"
 Shot "m363-routine-work"
 Press-Key "job-try-$job";Start-Sleep -Seconds 3;Check "routine_pending"
 $run=[int](python -c "import sqlite3,sys;print(sqlite3.connect(sys.argv[1]).execute('SELECT id FROM bot_runs WHERE job IS NOT NULL').fetchone()[0])" $db)
 if($run -lt 1){throw "Missing actual run id"}
 Press-Key "bot-0"
 Open-Context "tasks"
 $all=Controls "routine-filter"
 $allFilter=@($all|Where-Object{$_.Current.Name -eq "All" -and $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button -and $_.Current.BoundingRectangle.X -gt ($script:x+280) -and -not $_.Current.IsOffscreen})
 if($allFilter.Count -ne 1){throw "Exact All filter anchor missing"}
 $filterY=$allFilter[0].Current.BoundingRectangle.Y
 $f=@($all|Where-Object{$_.Current.Name -eq "Needs review" -and $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button -and $_.Current.BoundingRectangle.X -gt ($script:x+280) -and -not $_.Current.IsOffscreen -and [Math]::Abs($_.Current.BoundingRectangle.Y-$filterY) -lt 5})
 if($f.Count -ne 1){throw "Exact Needs review filter in All row missing"}
 $box=$f[0].Current.BoundingRectangle;Press ([int]($box.X+$box.Width/2-$script:x)) ([int]($box.Y+$box.Height/2-$script:y))
 $expectedDate=[string](python -c "import sqlite3,datetime,sys;at=sqlite3.connect(sys.argv[1]).execute('SELECT at FROM bot_runs WHERE id=?',(int(sys.argv[2]),)).fetchone()[0];print(datetime.datetime.fromtimestamp(at/1000).date().isoformat())" $db $run)
 if($expectedDate -notmatch "^\d{4}-\d{2}-\d{2}$"){throw "Invalid independent run date oracle $expectedDate"}
 "EXPECTED_RUN_LOCAL_DATE_MS $expectedDate"
 Assert-Screen "m363-routine-needs-review" ("(?i)Routine.*Needs review.*"+[regex]::Escape($expectedDate))
 Press-Key "m2-routine-$run";Check "routine_open";Shot "m363-routine-review"
 Press-Key "bot-save";Check "routine_saved";Shot "m363-routine-note-saved"
 Stop-Vestra;Open "assistant";Check "routine_saved"
 Open-Context "tasks"
 $all=Controls "routine-done-filter"
 $allFilter=@($all|Where-Object{$_.Current.Name -eq "All" -and $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button -and $_.Current.BoundingRectangle.X -gt ($script:x+280) -and -not $_.Current.IsOffscreen})
 if($allFilter.Count -ne 1){throw "Exact All filter anchor missing"}
 $filterY=$allFilter[0].Current.BoundingRectangle.Y
 $f=@($all|Where-Object{$_.Current.Name -eq "Done" -and $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button -and $_.Current.BoundingRectangle.X -gt ($script:x+280) -and -not $_.Current.IsOffscreen -and [Math]::Abs($_.Current.BoundingRectangle.Y-$filterY) -lt 5})
 if($f.Count -ne 1){throw "Exact Done filter in All row missing"}
 $box=$f[0].Current.BoundingRectangle;Press ([int]($box.X+$box.Width/2-$script:x)) ([int]($box.Y+$box.Height/2-$script:y))
 Assert-Screen "m363-routine-done-after-restart" ("(?i)Routine.*Done.*"+[regex]::Escape($expectedDate))
 $providerAfter=@(Get-Content m1-provider.jsonl -ErrorAction SilentlyContinue).Count
 if($providerAfter -ne $providerBefore){throw "Native local routine unexpectedly accessed provider: $providerBefore -> $providerAfter"}
 "EXACT_363_ROUTINE_DATE_INSTALLED_UAT_PASS local form, exact date, approval, Note and restart; provider calls unchanged $providerBefore"

} finally {
 Shot "m363-last";Stop-Vestra
 if($model -and -not $model.HasExited){Stop-Process -Id $model.Id -Force}
 Get-Content m1-model.txt,m1-modelerr.txt -ErrorAction SilentlyContinue|Select-Object -First 30
}

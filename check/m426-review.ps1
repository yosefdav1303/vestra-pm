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
  & python check/m426-review.py $db $phase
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
  [int]$found=python -c "import json,sqlite3,sys; r=sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',('native.chats',)).fetchone(); print(int(bool(r) and any(d['title']==sys.argv[2] and d['state']=='Done' and d['kind']=='Calculation' for c in json.loads(r[0])['chats'] for d in c.get('deeds',[]))))" $db $title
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
$env:VESTRA_LANG="en"
Install $Setup
Start-Process $app;Start-Sleep -Seconds 12;Stop-Vestra
Check "seed"
$model=Start-Process python -ArgumentList "check/m426-review-model.py" -PassThru -RedirectStandardOutput m1-model.txt -RedirectStandardError m1-modelerr.txt -WindowStyle Hidden
try {
 Start-Sleep -Seconds 3
 if($model.HasExited){throw "Local synthetic provider failed"}
 Open "assistant";Shot "m425-fresh-calc-initial"

 # Prior public fixture: actual workbook cancel/approve, full large review, then private history
 Attach "journal.xlsx";Ask "benerin file excel ini";Wait-Draft "journal.xlsx" 90;Check "small_before"
 Shot "m6-small-preview"
 Click-Choice "(?i)(?:\bcancel\b|\bbatal\b)" "small-cancel";Check "small_cancel"
 Attach "journal.xlsx";Ask "benerin file excel ini";Wait-Draft "journal.xlsx" 90;Check "small_before"
 Click-Approval "small-approve";Check "small_after"
 Stop-Vestra;Open "assistant";Check "small_after"
 Attach "large_journal.xlsx";Ask "rapikan file excel ini";Wait-Draft "large_journal.xlsx" 120;Check "large_before";Shot "m6-large-preview"
 Review-Visible "large" "Full source coverage" "F521"
 [W]::SetCursorPos($script:x+700,$script:y+430)|Out-Null
 for($i=0;$i -lt 180;$i++){[W]::mouse_event(0x0800,0,0,4294967176,[UIntPtr]::Zero);Start-Sleep -Milliseconds 30}
 Click-Approval "large-approve";Check "large_after"
 Stop-Vestra;Open "assistant";Check "large_after";Check "private_prefix"
 # The private chat remains visible locally, but no past private content leaves on any provider call.
 Ask "What was the fictional old estimate in this example?";Wait-Turn "LEGACY_QA_ESTIMATE_999" 90;Check "legacy_seed"
 Attach "stock.xlsx";Ask "Describe the attached workbook column headings and data limitations. Read only.";Wait-Turn "Synthetic read-only description" 90;Check "ordinary_caution"
 Attach "stock.xlsx";Ask "Create a plain editable Word document describing the attached workbook column headings and data limitations.";Wait-Provider "shaped_caution" 30
 Stop-Reply;Check "shaped_caution"
 # Cross the actual pre-M2 auto-fold threshold with visible same-chat turns above 15,000 characters.
 for($i=0;$i -lt 7;$i++){
  $prompt="M426_FOLD_PADDING_$i. Give a brief unrelated synthetic answer in chat. " + ("Neutral fictional context, no private data or instructions. " * 46)
  Ask $prompt
  Wait-Turn ("M426_PADDING_ACK_"+$i) 90;Check "privacy_padding"
 }
 Start-Sleep -Seconds 12;Check "privacy_fold_threshold";Shot "m426-private-history-fold-threshold"
 Stop-Vestra;Open "assistant";Check "privacy_fold_threshold"
 # Verify original scope rejection, source stale review refusal, cancellation, exact two-cell approval.
 $prompt="Update file excel ini. Pada sheet Data, set E5 menjadi =B5-C5, dan F7 menjadi =E7-D7. Tidak perlu memperbaiki sel lain."
 Attach "stock.xlsx";Ask $prompt;Wait-Provider "excel_scope_invalid" 40;Start-Sleep -Seconds 5;Check "scope_rejected"
 $errorWords=[string](Visible-Text "m426-scope-rejected");"Scope rejection OCR: "+$errorWords
 if($errorWords -notmatch "(?i)(?:scope|cakupan|exceeded|requested|workbook.*changed)"){throw "No visible scope rejection in installed app"}
 Attach "stock.xlsx";Ask $prompt;Wait-Draft "stock.xlsx" 90;Check "stalechange"
 Click-Approval "stock-stale";Check "afterstale"
 Attach "stock.xlsx";Ask $prompt;Wait-Draft "stock.xlsx" 90;Check "stock_before"
 Click-Choice "(?i)(?:\bcancel\b|\bbatal\b)" "stock-cancel";Check "stock_cancel"
 Attach "stock.xlsx";Ask $prompt;Wait-Draft "stock.xlsx" 90;Check "stock_before"
 Click-Approval "stock-approve";Check "stock_after"
 Stop-Vestra;Open "assistant";Check "stock_after"
 # Actual deterministic engine routes with no raw cell values sent to model planning.
 Attach "calc.xlsx";Ask "Hitung total Revenue dari workbook ini";Wait-Calc "sum: Revenue" 90;Check "calc"
 Shot "m425-calc-result"
 # Same exact candidate calculation method was physically opened in run 52771175991; focus remaining fresh forecast.
 Attach "sales.xlsx";Ask '/calc {"op":"sum","column":"Omzet_IDR","sheet":"Penjualan_Bulanan","range":"B2:B31"}';Wait-Calc "sum: Omzet_IDR" 90;Check "calc_sales"
 Attach "sales.xlsx";Ask '/calc {"op":"holt_winters","column":"Omzet_IDR","sheet":"Penjualan_Bulanan","range":"B2:B31","season":12,"horizon":12}';Wait-Calc "holt_winters: Omzet_IDR" 90;Check "forecast_sales";Shot "m425-forecast-sales"
 Attach "sales.xlsx";Ask '/calc {"op":"holt_winters","column":"Laba_Bersih_IDR","sheet":"Penjualan_Bulanan","range":"E2:E31","season":12,"horizon":12}';Wait-Calc "holt_winters: Laba_Bersih_IDR" 90;Check "forecast_profit";Shot "m425-forecast-profit"
 Attach "sales.xlsx";Ask "Update file excel ini. Pada sheet Penjualan_Bulanan, set Z2 menjadi =SUM(B2:B31). Tidak perlu memperbaiki sel lain.";Wait-Draft "sales.xlsx" 90;Check "sales_formula_before";Check "privacy_sales_planner"
 Click-Approval "sales-formula-approve";Check "sales_formula"
 Attach "journal.xlsx";Ask '/calc {"op":"reconcile","column":"Debit","other_column":"Kredit","sheet":"Jurnal_Kas_Q4_2026","range":"E2:E10"}';Wait-Calc "reconcile: Debit" 90;Check "journal_calc"
 # Actual native Notes table calculation accepts only visible user action.
 Stop-Vestra;Open "notes";Shot "m425-note-list"
 $screen=(Resolve-Path "m425-note-list.jpg").Path
 $ocr=& powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File check/m1-ocr.ps1 -Path $screen -Pattern "__ALL__"
 "Note screenshot OCR: " + ($ocr -join " | ")
 if(($ocr -join " ") -notmatch "Original note content"){
   try { Press-Control "Calc UAT" } catch { Click-Text "(?i)Calc\s+UAT" "note-open" }
 }
 Shot "m425-note-open"
 $all=Controls "note-table"
 $cells=@($all|Where-Object{$_.Current.Name -eq "Table cell" -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 5})
 if($cells.Count -gt 0){$box=$cells[0].Current.BoundingRectangle;Rest ([int]($box.X+$box.Width/2-$script:x)) ([int]($box.Y+$box.Height/2-$script:y))}
 else{Rest 650 280}
 Click-NoteButton "Calculate" "(?i)(?:Calculate|Hitung)" "note-calculate"
 Click-NoteButton "Preview calculation" "(?i)(?:Preview\s+calculation|Pratinjau\s+hitungan)" "note-preview";Check "note_before"
 $preview=[string](Visible-Text "m425-note-preview-visible");"Preview OCR: "+$preview
 if($preview -notmatch "220"){Scroll-Note 4;$preview=[string](Visible-Text "m425-note-preview-visible-scrolled");"Preview OCR scrolled: "+$preview}
 if($preview -notmatch "220"){throw "Actual preview result 220 not visible"}
 Click-NoteButton "Calculated by Local Engine: method" "(?i)(?:Dihitung\s+Engine\s+Lokal:?\s+metode|Calculated\s+by\s+Local\s+Engine:?\s+method)" "note-method"
 Click-NoteButton "Accept: insert result into note" "(?i)Accept.*insert\s+result\s+into\s+note" "note-accept"
 Wait-NoteInserted;Check "note_after";Shot "m425-note-accepted"
 Stop-Vestra;Open "notes";Check "note_after";Shot "m425-note-persisted"
 Click-NoteButton "Calculated by Local Engine: saved snapshot" "(?i)Calculated\s+by\s+Local\s+Engine:?\s+saved\s+snapshot" "note-saved-method"
 Shot "m425-note-saved-method"
 Stop-Vestra;Open "assistant"
 Ask "M426_FINAL_UNRELATED. Answer in chat only: synthetic neutral fact about a fictional bird.";Wait-Turn "M426_FINAL_ACK" 90
 Check "privacy_final"
 "EXACT_426_FINANCE_PRIVACY_FUNCTIONAL_INSTALLED_UAT_PASS"
} finally {
 Shot "m425-last"
 Stop-Vestra
 if($model -and -not $model.HasExited){Stop-Process -Id $model.Id -Force}
 Get-Content m1-model.txt,m1-modelerr.txt -ErrorAction SilentlyContinue|Select-Object -First 30
}

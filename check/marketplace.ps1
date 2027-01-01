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
  [StructLayout(LayoutKind.Sequential)] struct MonitorInfo { public int size; public R monitor, work; public uint flags; }
  [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr w, uint flags);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool GetMonitorInfo(IntPtr monitor, ref MonitorInfo info);
  public static bool WorkArea(IntPtr w, out R work) {
    work = new R();
    IntPtr monitor = MonitorFromWindow(w, 2);
    if (monitor == IntPtr.Zero) return false;
    MonitorInfo info = new MonitorInfo(); info.size = Marshal.SizeOf(typeof(MonitorInfo));
    if (!GetMonitorInfo(monitor, ref info)) return false;
    work = info.work; return true;
  }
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
$script:x = 0; $script:y = 0; $script:w=1000; $script:h=680
function Place([int]$targetWidth=1000,[int]$targetHeight=680) {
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
  $o = New-Object W+R; $c = New-Object W+R; $work = New-Object W+R
  if(-not [W]::GetWindowRect($w,[ref]$o) -or -not [W]::GetClientRect($w,[ref]$c) -or -not [W]::WorkArea($w,[ref]$work)){throw "Unable to verify native monitor work area"}
  $dw = [Math]::Max(0,($o.r-$o.l)-($c.r-$c.l)); $dh = [Math]::Max(0,($o.b-$o.t)-($c.b-$c.t))
  $outerWidth=[Math]::Min($targetWidth+$dw,($work.r-$work.l)-16)
  $outerHeight=[Math]::Min($targetHeight+$dh,($work.b-$work.t)-16)
  if($outerWidth -lt 800 -or $outerHeight -lt 520){throw "Monitor work area too small for installed physical diagnostic"}
  if(-not [W]::SetWindowPos($w,[IntPtr]::Zero,($work.l+8),($work.t+8),$outerWidth,$outerHeight,4)){throw "Unable to place window inside monitor work area"}
  [W]::SetForegroundWindow($w) | Out-Null
  Start-Sleep -Milliseconds 900
  $p = New-Object W+P
  if(-not [W]::ClientToScreen($w,[ref]$p) -or -not [W]::GetClientRect($w,[ref]$c) -or -not [W]::WorkArea($w,[ref]$work)){throw "Unable to verify actual native client rectangle"}
  $script:x=$p.x; $script:y=$p.y; $script:w=$c.r-$c.l; $script:h=$c.b-$c.t
  "Actual monitor rcWork [$($work.l),$($work.t),$($work.r),$($work.b)] client [$script:x,$script:y,$($script:x+$script:w),$($script:y+$script:h)]"
  if($script:w -lt 780 -or $script:h -lt 500 -or $script:x -lt $work.l -or $script:y -lt $work.t -or ($script:x+$script:w) -gt $work.r -or ($script:y+$script:h) -gt $work.b){throw "Actual client does not fit entirely inside monitor work area"}
  "WORK_AREA_CLIENT_CONTAINED_PASS"
}
function Press([int]$a, [int]$b) {
  [W]::SetCursorPos($script:x + $a, $script:y + $b) | Out-Null; Start-Sleep -Milliseconds 400
  [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 1100
}
function Rest([int]$a, [int]$b) { [W]::SetCursorPos($script:x + $a, $script:y + $b) | Out-Null; Start-Sleep -Milliseconds 900 }
function Shot([string]$name) {
  $b = New-Object System.Drawing.Bitmap $script:w, $script:h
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
  if ((Get-FileHash $script:app -Algorithm SHA256).Hash -ne "D656230C7B6CD29624D6053697C789BEA55755AB8F976EB7A743FEAE6F8EB6C1" -or (Get-Item $script:app).VersionInfo.ProductVersion -ne "0.12.0-rc.1"){throw "Installed binary identity mismatch"}
  "installed $script:app version $((Get-Item $script:app).VersionInfo.ProductVersion) sha $((Get-FileHash $script:app).Hash)"
}
function Open([string]$page) {
  $p = Start-Process $script:app -ArgumentList $page -PassThru; Start-Sleep -Seconds 9
  if ($p.HasExited) { throw "Vestra closed by itself" }
  Place
}


$script:askCount=0
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, WindowsBase
function Dump-Controls([string]$label) {
  $win=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
  $all=$win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $all | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)" } | Set-Content "skill-controls-$label.txt"
  return $all
}

# Prove the screen point is actually the intended app control, not the taskbar or another window.
function Hit-Key([int]$cx,[int]$cy,[string]$key){
 try{
   $point=[System.Windows.Point]::new([double]($script:x+$cx),[double]($script:y+$cy))
   $hit=[System.Windows.Automation.AutomationElement]::FromPoint($point)
   $vestra=@(Get-Process Vestra -ErrorAction SilentlyContinue|ForEach-Object Id)
   for($i=0;$i -lt 20 -and $null -ne $hit;$i++){
     if($hit.Current.AutomationId -eq $key -and $hit.Current.ProcessId -in $vestra){return $true}
     $hit=[System.Windows.Automation.TreeWalker]::RawViewWalker.GetParent($hit)
   }
 }catch{Write-Host "Exact UIA point check could not attest $key : $_"}
 return $false
}
function Key([string]$key){
 for($attempt=0;$attempt -lt 28;$attempt++){
   $all=Dump-Controls ("key-"+$key)
   $hit=@($all|Where-Object{$_.Current.AutomationId -eq $key -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 5 -and $_.Current.BoundingRectangle.Height -gt 5})
   if($hit.Count -eq 1){
     $r=$hit[0].Current.BoundingRectangle
     $cx=[int]($r.X+$r.Width/2-$script:x);$cy=[int]($r.Y+$r.Height/2-$script:y)
     if($cx -gt 2 -and $cx -lt ($script:w-2) -and $cy -gt 2 -and $cy -lt ($script:h-2)){
       [W]::SetCursorPos($script:x+$cx,$script:y+$cy)|Out-Null
       Start-Sleep -Milliseconds 250
       if(Hit-Key $cx $cy $key){
         "Exact visible physical hit $key $($hit[0].Current.Name) at $cx,$cy rect $r"
         [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90
         [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 1100
         return
       }
       "Exact UIA key $key at $cx,$cy is occluded or not hit; scroll and re-read, no click"
     }
   }
   [W]::SetCursorPos(($script:x+$script:w-180),($script:y+$script:h-190))|Out-Null
   $delta=if($attempt -lt 12){[uint32]4294966816}else{[uint32]480}
   [W]::mouse_event(0x800,0,0,$delta,[UIntPtr]::Zero)
   Start-Sleep -Milliseconds 550
 }
 Shot ("skill-missing-"+$key);throw "Exact visible control $key missing; no blind click"
}
function Put([string]$key,[string]$value){
 Key $key
 $env:ACTION_UAT_TEXT=$value
 & powershell.exe -NoProfile -STA -Command 'Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::SetText($env:ACTION_UAT_TEXT)'
 if($LASTEXITCODE -ne 0){throw "Synthetic clipboard failure"}
 [System.Windows.Forms.SendKeys]::SendWait("^a");[System.Windows.Forms.SendKeys]::SendWait("^v")
 Start-Sleep -Milliseconds 500
}
# The TextArea shell and its inner UIA Edit have different keys. Their rectangles can extend
# outside the scroll pane. In the prior run the shell centre was y80, above the profile y104,
# so a hit test on the parent group did not prove a click in the actual text input.
function MarkdownTarget {
 $all=Dump-Controls "markdown-target"
 $groups=@($all|Where-Object{$_.Current.AutomationId -eq "bot-skill-markdown"})
 $viewports=@($all|Where-Object{$_.Current.AutomationId -eq "bot-profile-body"})
 if($groups.Count -ne 1 -or $viewports.Count -ne 1){throw "Expected one Markdown group and one profile viewport"}
 $desc=$groups[0].FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
 $fields=@($desc|Where-Object{$_.Current.ControlType.ProgrammaticName -eq "ControlType.Edit" -and $_.Current.Name -eq "Markdown" -and $_.Current.AutomationId -eq "input"})
 if($fields.Count -ne 1){throw "Expected one named actual Markdown Edit inside its group"}
 return [pscustomobject]@{Field=$fields[0];Viewport=$viewports[0]}
}
function ElementId($element){
 if($null -eq $element){return ""}
 return ($element.GetRuntimeId() -join ":")
}
function AssertMarkdownFocus($element){
 $actual=[System.Windows.Automation.AutomationElement]::FocusedElement
 $expectedId=ElementId $element
 $vestra=@(Get-Process Vestra -ErrorAction SilentlyContinue|ForEach-Object Id)
 if([string]::IsNullOrEmpty($expectedId) -or (ElementId $actual) -ne $expectedId -or $actual.Current.ProcessId -notin $vestra -or -not $actual.Current.HasKeyboardFocus){
   throw "The real Markdown inner Edit does not have keyboard focus"
 }
}
function AssertMarkdownValue($element,[string]$value,[string]$phase){
 $wanted=$value.Replace("`r`n","`n")
 $readable=@()
 try{
   $vp=$element.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
   $readable+=([string]$vp.Current.Value).Replace("`r`n","`n")
 }catch{}
 try{
   $tp=$element.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
   $readable+=([string]$tp.DocumentRange.GetText(-1)).Replace("`r`n","`n")
 }catch{}
 if(-not @($readable|Where-Object{$_ -ceq $wanted}).Count){
   $lens=@($readable|ForEach-Object{$_.Length}) -join ","
   throw "Exact Markdown Edit value mismatch before Save ($phase): expected chars $($wanted.Length), readable lengths [$lens]"
 }
 "EXACT_MARKDOWN_INPUT_VALUE_PASS $phase chars=$($wanted.Length)"
}
function PutMarkdown([string]$before,[string]$value){
 $clicked=$false
 for($attempt=0;$attempt -lt 20;$attempt++){
   $target=MarkdownTarget
   $field=$target.Field
   $r=$field.Current.BoundingRectangle; $v=$target.Viewport.Current.BoundingRectangle
   # The click point must be inside the visible intersection, not merely the un-clipped
   # accessibility rectangle, and it must resolve to the exact inner input in this process.
   $left=[Math]::Max([Math]::Max($r.Left,$v.Left),$script:x+2)
   $right=[Math]::Min([Math]::Min($r.Right,$v.Right),$script:x+$script:w-2)
   $top=[Math]::Max([Math]::Max($r.Top,$v.Top),$script:y+2)
   $bottom=[Math]::Min([Math]::Min($r.Bottom,$v.Bottom),$script:y+$script:h-2)
   $id=ElementId $field
   if($right-$left -gt 12 -and $bottom-$top -gt 12 -and -not [string]::IsNullOrEmpty($id)){
     $ax=[int](($left+$right)/2);$ay=[int](($top+$bottom)/2)
     [W]::SetCursorPos($ax,$ay)|Out-Null;Start-Sleep -Milliseconds 250
     $hit=[System.Windows.Automation.AutomationElement]::FromPoint([System.Windows.Point]::new([double]$ax,[double]$ay))
     for($i=0;$i -lt 20 -and $null -ne $hit;$i++){
       if((ElementId $hit) -eq $id -and $hit.Current.ProcessId -eq $field.Current.ProcessId){
         Write-Host "Physical exact inner Markdown Edit hit [$ax,$ay], visible intersection [$left,$top,$right,$bottom], profile rect $v"
         Press ($ax-$script:x) ($ay-$script:y)
         $clicked=$true;break
       }
       $hit=[System.Windows.Automation.TreeWalker]::RawViewWalker.GetParent($hit)
     }
   }
   if($clicked){break}
   # Scroll OUTSIDE the nested editor, within the left padding of the actual profile viewport.
   [W]::SetCursorPos([int]($v.Left+6),[int]($v.Top+$v.Height/2))|Out-Null
   $delta=if($attempt -lt 10){[uint32]480}else{[uint32]4294966816}
   [W]::mouse_event(0x800,0,0,$delta,[UIntPtr]::Zero);Start-Sleep -Milliseconds 550
 }
 if(-not $clicked){Shot "skill-markdown-no-visible-edit";throw "No visible exact Markdown Edit; no blind keyboard input"}
 $field=(MarkdownTarget).Field
 AssertMarkdownFocus $field
 AssertMarkdownValue $field $before "before"
 $env:ACTION_UAT_TEXT=$value
 & powershell.exe -NoProfile -STA -Command 'Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::SetText($env:ACTION_UAT_TEXT)'
 if($LASTEXITCODE -ne 0){throw "Synthetic clipboard failure"}
 [System.Windows.Forms.SendKeys]::SendWait("^a");[System.Windows.Forms.SendKeys]::SendWait("^v")
 Start-Sleep -Milliseconds 800
 $field=(MarkdownTarget).Field
 AssertMarkdownFocus $field
 AssertMarkdownValue $field $value "edited"
 Shot "skill-marketplace-verified-input-before-save"
}



function Check([string]$phase){
 python check/marketplace.py $db $phase
 if($LASTEXITCODE -ne 0){throw "Marketplace oracle failed $phase"}
}
function Profile([int]$bot){
 Key "bot-$bot";Key "bot-panel-toggle";Key "panel-settings";Key "bot-marketplace-open"
}
function Preview(){
 Key "bot-marketplace-preview-meeting-summary"
 $all=Dump-Controls "marketplace-preview"
 $actual=@($all|ForEach-Object{$_.Current.Name}) -join " "
 foreach($needle in @('permissions: []','Meeting summary','List decisions first and distinguish proposals from confirmed decisions.','Ask before relying on missing information')){
   if($actual.IndexOf($needle,[StringComparison]::OrdinalIgnoreCase) -lt 0){throw "Exact complete preview absent: $needle"}
 }
 Shot "skill-marketplace-preview"
}
$env:VESTRA_LANG="en"
Install $Setup
Start-Process $app;Start-Sleep -Seconds 12;Stop-Vestra
Check "seed"
$model=Start-Process python -ArgumentList "check/legacy-model.py" -PassThru -RedirectStandardOutput skill-model.txt -RedirectStandardError skill-model-errors.txt -WindowStyle Hidden
try {
 Start-Sleep -Seconds 2
 if($model.HasExited){throw "Local synthetic provider failed"}
 Open "assistant";Profile 0
 Put "bot-marketplace-search" "data";Key "bot-marketplace-tag-analysis"
 $a=Dump-Controls "marketplace-search"
 if(@($a|Where-Object{$_.Current.AutomationId -eq "bot-marketplace-preview-data-check"}).Count -ne 1 -or @($a|Where-Object{$_.Current.AutomationId -eq "bot-marketplace-preview-meeting-summary"}).Count -ne 0){throw "Search/tag did not filter actual catalog"}
 Shot "skill-marketplace-filter"
 Key "bot-marketplace-tag-all";Put "bot-marketplace-search" "meeting"
 Preview;Check "before";Key "bot-marketplace-cancel";Check "before"
 Preview;Key "bot-marketplace-confirm";Check "installed0";Shot "skill-marketplace-installed0"
 Key "bot-marketplace-open";Preview;Key "bot-marketplace-confirm";Check "installed0"
 Key "bot-marketplace-back"
 $id=[int](python -c "import sqlite3,sys;print(sqlite3.connect(sys.argv[1]).execute('SELECT id FROM bot_skills WHERE bot=0').fetchone()[0])" $db)
 Key "bot-skill-$id";Key "bot-skill-edit"
 $raw=Get-Content (Join-Path (Split-Path (Split-Path $db)) "bots/0/skills/vestra-managed-$id/SKILL.md") -Raw
 PutMarkdown $raw ($raw.Replace("Meeting summary","Edited meeting summary"))
 Key "bot-skill-markdown-save";Check "edited0";Shot "skill-marketplace-edited0"
 Stop-Vestra;Open "assistant";Check "edited0"
 Profile 100;Preview;Check "edited0";Key "bot-marketplace-confirm";Check "installed100";Shot "skill-marketplace-installed100"
 Stop-Vestra;Open "assistant";Check "installed100"
 Profile 0;Preview;Key "bot-marketplace-confirm";Check "installed100"
 "INSTALLED_MARKETPLACE_PASS exact static search/tag/full preview, cancel, editable managed local files, per-bot ownership, duplicate/restart and zero provider calls"
 Stop-Vestra;Open "assistant";Place 1000 576
 if($script:h -gt 576){throw "Short client height not attained"}
 "NARROW_CLIENT_SIZE $script:w x $script:h"
 Check "installed100"
 Key "bot-100";Key "bot-panel-toggle";Key "panel-settings"
 $id=[int](python -c "import sqlite3,sys;print(sqlite3.connect(sys.argv[1]).execute('SELECT id FROM bot_skills WHERE bot=100').fetchone()[0])" $db)
 Key "bot-skill-$id";Key "bot-skill-edit"
 $raw=Get-Content (Join-Path (Split-Path (Split-Path $db)) "bots/100/skills/vestra-managed-$id/SKILL.md") -Raw
 PutMarkdown $raw ($raw.Replace("Meeting summary","Edited meeting summary"))
 Key "bot-skill-markdown-save";Check "narrow_edited100"
 Stop-Vestra;Open "assistant";Check "narrow_edited100"
 "INSTALLED_MARKETPLACE_NARROW_EDIT_RESTART_PASS"
} finally {
 Shot "skill-marketplace-last";Stop-Vestra
 if(!$model.HasExited){Stop-Process -Id $model.Id -Force}
}

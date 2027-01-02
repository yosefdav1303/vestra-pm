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
  $o = New-Object W+R; $c = New-Object W+R; $work = New-Object W+R
  if(-not [W]::GetWindowRect($w,[ref]$o) -or -not [W]::GetClientRect($w,[ref]$c) -or -not [W]::WorkArea($w,[ref]$work)){throw "Unable to verify native monitor work area"}
  $dw = [Math]::Max(0,($o.r-$o.l)-($c.r-$c.l)); $dh = [Math]::Max(0,($o.b-$o.t)-($c.b-$c.t))
  $outerWidth=[Math]::Min(1000+$dw,($work.r-$work.l)-16)
  $outerHeight=[Math]::Min(680+$dh,($work.b-$work.t)-16)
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

function Check([string]$phase){
 python check/template-marketplace.py $db $phase
 if($LASTEXITCODE -ne 0){throw "Template marketplace oracle failed $phase"}
}
# Click a unique named native control only if actual point maps to that exact UIA runtime ID.
function Name-Key([string]$name){
 $all=Dump-Controls ("name-"+$name)
 $hits=@($all|Where-Object{$_.Current.Name -eq $name -and $_.Current.IsKeyboardFocusable -and $_.Current.IsEnabled -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 5 -and $_.Current.BoundingRectangle.Height -gt 5})
 if($hits.Count -ne 1){throw "Expected exactly one visible native button named $name"}
 $target=$hits[0];$r=$target.Current.BoundingRectangle
 $cx=[int]($r.X+$r.Width/2-$script:x);$cy=[int]($r.Y+$r.Height/2-$script:y)
 if($cx -le 2 -or $cx -ge ($script:w-2) -or $cy -le 2 -or $cy -ge ($script:h-2)){throw "Native button $name outside client"}
 $id=$target.Current.AutomationId
 if($id){Key $id;return}
 [W]::SetCursorPos($script:x+$cx,$script:y+$cy)|Out-Null;Start-Sleep -Milliseconds 250
 $point=[System.Windows.Point]::new([double]($script:x+$cx),[double]($script:y+$cy))
 $hit=[System.Windows.Automation.AutomationElement]::FromPoint($point)
 $vestra=@(Get-Process Vestra -ErrorAction SilentlyContinue|ForEach-Object Id)
 $runtime=$target.GetRuntimeId() -join ','
 for($i=0;$i -lt 20 -and $null -ne $hit;$i++){
   if(($hit.GetRuntimeId() -join ',') -eq $runtime -and $hit.Current.ProcessId -in $vestra){
     "Exact visible physical named hit $name at $cx,$cy rect $r"
     [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90
     [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 1100
     return
   }
   $hit=[System.Windows.Automation.TreeWalker]::RawViewWalker.GetParent($hit)
 }
 throw "Native button $name point not exact; no click"
}
function Profile([int]$bot){
 Key "bot-$bot";Key "bot-panel-toggle";Key "panel-settings"
}
function Preview(){
 Key "bot-template-preview-file-note"
 $all=Dump-Controls "template-preview"
 $actual=@($all|ForEach-Object{$_.Current.Name}) -join " "
 $digest=[string](python check/template-marketplace.py $db digest)
 if($LASTEXITCODE -ne 0 -or $digest -notmatch '^[a-f0-9]{64}$'){throw "Independent graph digest invalid"}
 foreach($needle in @("Destination: new workspace-global Canvas","Editable draft only","$digest",'"nodes"','".txt"','"Trim"','"Note"','"edges"','"hop_limit"','"timeout_ms"')){
   if($actual.IndexOf($needle,[StringComparison]::OrdinalIgnoreCase) -lt 0){throw "Full preview missing exact $needle"}
 }
 Shot "skill-template-preview"
}
function Open-ExactCanvas([int]$canvas){
 Name-Key "Canvas";Key "canvas-switch";Key "canvas-$canvas";Key "workflow-mode"
}
$env:VESTRA_LANG="en"
Install $Setup
Start-Process $app;Start-Sleep -Seconds 12;Stop-Vestra
Check "seed"
$model=Start-Process python -ArgumentList "check/legacy-model.py" -PassThru -RedirectStandardOutput skill-model.txt -RedirectStandardError skill-model-errors.txt -WindowStyle Hidden
try {
 Start-Sleep -Seconds 2
 if($model.HasExited){throw "Local synthetic provider failed"}
 Open "assistant";Profile 0;Key "bot-template-marketplace-open"
 Put "bot-template-search" "markdown";Key "bot-template-tag-exports"
 $a=Dump-Controls "template-search"
 if(@($a|Where-Object{$_.Current.AutomationId -eq "bot-template-preview-schedule-markdown"}).Count -ne 1 -or @($a|Where-Object{$_.Current.AutomationId -eq "bot-template-preview-file-note"}).Count -ne 0){throw "Search/tag did not filter native catalog"}
 Shot "skill-template-filter"
 Key "bot-template-tag-all";Put "bot-template-search" "file"
 Preview;Check "before";Key "bot-template-cancel";Check "before"
 Preview;Key "bot-template-confirm";Check "installed";Shot "skill-template-created"
 Preview;Key "bot-template-confirm";Check "installed";Shot "skill-template-duplicate"
 Key "bot-profile-panel-close";Profile 100
 $a=Dump-Controls "template-restricted"
 if(@($a|Where-Object{$_.Current.AutomationId -eq "bot-template-marketplace-open" -or $_.Current.AutomationId -eq "bot-template-confirm"}).Count -ne 0){throw "Restricted bot exposed global template catalog"}
 Check "installed";Shot "skill-template-restricted"
 $id=[int](python -c "import sqlite3,sys;print(sqlite3.connect(sys.argv[1]).execute('SELECT canvas_id FROM canvas_template_installs WHERE template_id=?',('file-note',)).fetchone()[0])" $db)
 if($id -lt 1){throw "Exact template receipt Canvas id missing"}
 Stop-Vestra;Open "home";Open-ExactCanvas $id
 Shot "skill-template-canvas-original";Check "installed"
 Key "workflow-node-2";Key "workflow-kind";Key "workflow-save"
 Check "edited";Shot "skill-template-canvas-edited"
 Stop-Vestra;Open "home";Open-ExactCanvas $id;Check "edited";Shot "skill-template-canvas-reopened"
 Stop-Vestra;Open "assistant";Profile 0;Key "bot-template-marketplace-open"
 Preview;Key "bot-template-confirm";Check "edited"
 "INSTALLED_CANVAS_TEMPLATE_PASS exact owner-only search/tag/full graph preview, Cancel, new local copy, duplicate/restricted denied, real Workflow edit/restart, zero provider/trigger/run"
}finally{
 Shot "skill-template-last";Stop-Vestra
 if(!$model.HasExited){Stop-Process -Id $model.Id -Force}
}

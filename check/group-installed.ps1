param([string]$Setup)
$ErrorActionPreference="Stop"
if (-not $env:GITHUB_ACTIONS) { throw "This isolated synthetic installed UAT is CI-only" }
# The artifact access token is not needed by Vestra or the fake provider.
$env:GH_TOKEN=$null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l,t,r,b; }
  [StructLayout(LayoutKind.Sequential)] public struct P { public int x,y; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w,out R r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w,out R r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr w,ref P p);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w,IntPtr a,int x,int y,int cx,int cy,uint f);
  private delegate bool Each(IntPtr w,IntPtr d);
  [DllImport("user32.dll")] private static extern bool EnumWindows(Each e,IntPtr d);
  [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr w,out uint p);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] private static extern int GetWindowText(IntPtr w,System.Text.StringBuilder s,int n);
  static string Title(IntPtr w){var s=new System.Text.StringBuilder(200);GetWindowText(w,s,200);return s.ToString();}
  static bool Ours(IntPtr w){uint p;GetWindowThreadProcessId(w,out p);try{return System.Diagnostics.Process.GetProcessById((int)p).ProcessName=="Vestra";}catch{return false;}}
  public static IntPtr Notch(){var found=IntPtr.Zero;EnumWindows((w,d)=>{if(IsWindowVisible(w)&&Ours(w)&&Title(w)=="Vestra Notch"){found=w;return false;}return true;},IntPtr.Zero);return found;}
  public static IntPtr Main(){var found=IntPtr.Zero;EnumWindows((w,d)=>{R r;if(IsWindowVisible(w)&&Ours(w)&&Title(w)=="Vestra"&&GetWindowRect(w,out r)&&r.b-r.t>380){found=w;return false;}return true;},IntPtr.Zero);return found;}
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] private static extern int GetClassName(IntPtr w,System.Text.StringBuilder s,int n);
  public static string ForegroundClass(){var s=new System.Text.StringBuilder(200);GetClassName(GetForegroundWindow(),s,200);return s.ToString();}
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint x,uint y,uint d,UIntPtr e);
}
"@
$script:x=0;$script:y=0;$script:w=1000;$script:h=680;$script:root=$null
$app=Join-Path $env:LOCALAPPDATA "Programs\Vestra Rune\Vestra.exe"
$source=Join-Path $env:RUNNER_TEMP ("vestra-group-433-"+[guid]::NewGuid())
$env:VESTRA_WORKSPACE_ROOT=$source
$env:VESTRA_LANG="en"
$script:model=$null
function Py([string]$phase,[string]$root,[string]$extra="") {
  if($extra){python check/group-fixture.py $phase $root $extra}else{python check/group-fixture.py $phase $root}
  if($LASTEXITCODE -ne 0){throw "synthetic fixture assertion failed: $phase"}
}
function Stop-Vestra {
  Get-Process Vestra -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Seconds 2
}
function Place {
  $w=[IntPtr]::Zero
  foreach($i in 1..35){$w=[W]::Main();if($w -ne [IntPtr]::Zero){break};Start-Sleep -Seconds 1}
  if($w -eq [IntPtr]::Zero){throw "no installed Vestra window"}
  Start-Sleep -Seconds 3
  $o=New-Object W+R;$c=New-Object W+R
  [W]::GetWindowRect($w,[ref]$o)|Out-Null;[W]::GetClientRect($w,[ref]$c)|Out-Null
  $dw=($o.r-$o.l)-$c.r;$dh=($o.b-$o.t)-$c.b
  [W]::SetWindowPos($w,[IntPtr]::Zero,12,56,1000+$dw,680+$dh,0)|Out-Null
  [W]::SetForegroundWindow($w)|Out-Null;Start-Sleep -Milliseconds 900
  $p=New-Object W+P;[W]::ClientToScreen($w,[ref]$p)|Out-Null;[W]::GetClientRect($w,[ref]$c)|Out-Null
  $script:x=$p.x;$script:y=$p.y;$script:w=$c.r;$script:h=$c.b
  "client $($c.r)x$($c.b) at $($p.x),$($p.y)"
}
function Open-App([string]$root,[string]$page) {
  $env:VESTRA_WORKSPACE_ROOT=$root;$script:root=$root
  $p=Start-Process $app -ArgumentList $page -PassThru
  Start-Sleep -Seconds 9
  if($p.HasExited){throw "Vestra closed on launch: $page"}
  Place
}
function Shot([string]$label) {
  $bitmap=[System.Drawing.Bitmap]::new($script:w,$script:h)
  $g=[System.Drawing.Graphics]::FromImage($bitmap)
  try{$g.CopyFromScreen($script:x,$script:y,0,0,$bitmap.Size);$bitmap.Save((Join-Path $PWD "group-$label.png"))}
  finally{$g.Dispose();$bitmap.Dispose()}
}
function Controls([string]$label) {
  $w=[W]::Main();if($w -eq [IntPtr]::Zero){throw "no app window"}
  $win=[System.Windows.Automation.AutomationElement]::FromHandle($w)
  $all=$win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $all|ForEach-Object{"$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)"}|Set-Content "group-controls-$label.txt"
  return $all
}
function Visible($node){
  $r=$node.Current.BoundingRectangle;$cx=$r.X+$r.Width/2;$cy=$r.Y+$r.Height/2
  return (-not $node.Current.IsOffscreen -and $r.Width -gt 4 -and $r.Height -gt 4 -and
    $cx -gt $script:x -and $cx -lt ($script:x+$script:w) -and $cy -gt $script:y -and $cy -lt ($script:y+$script:h))
}
function Pointer($r){
  [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null;Start-Sleep -Milliseconds 300
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 1100
}
function Scroll([bool]$up){
  [W]::SetCursorPos($script:x+700,$script:y+500)|Out-Null
  $delta=if($up){[uint32]2400}else{[uint32]4294966696}
  [W]::mouse_event(0x800,0,0,$delta,[UIntPtr]::Zero);Start-Sleep -Milliseconds 650
}
function Press-Control([string]$id,[string]$name,[string]$label){
  Scroll $true
  for($attempt=0;$attempt -lt 10;$attempt++){
    $match=@()
    try{
      $all=Controls "$label-$attempt"
      $match=@($all|Where-Object{(($_.Current.AutomationId -eq $id) -or ($_.Current.Name -eq $name)) -and (Visible $_)})
    }catch{Write-Host "UI refresh: $_"}
    # Never retry a mutating click if its subsequent capture/check fails.
    if($match.Count -gt 0){Pointer $match[0].Current.BoundingRectangle;Shot $label;return}
    Scroll $false
  }
  Shot "$label-missing";throw "no real visible control $name ($id)"
}

function Wait-Group([string]$condition) {
  foreach($i in 1..45){
    $ok=python check/group-fixture.py wait $source $condition
    if($LASTEXITCODE -ne 0){throw "group DB probe failed"}
    if([int]$ok -eq 1){return}
    Start-Sleep -Milliseconds 650
  }
  Shot "wait-failed";throw "group condition not reached: $condition"
}
function By-Key([string]$key,[string]$label){
  for($i=0;$i -lt 7;$i++){
    $all=Controls "$label-$i"
    $match=@($all|Where-Object{($_.Current.AutomationId -eq $key)-and(Visible $_)})
    if($match.Count){return $match[0]}
    Start-Sleep -Milliseconds 500
  }
  Shot "$label-missing";throw "actual eligible control missing: $key"
}
function Click-Key([string]$key,[string]$label){
  $node=By-Key $key $label;Pointer $node.Current.BoundingRectangle;Shot $label
}
function Group-Ask([string]$words,[string]$label){
  $all=Controls "$label-before"
  $edit=@($all|Where-Object{(Visible $_)-and($_.Current.AutomationId -eq "group-input" -or $_.Current.Name -like "Write a group message*")})
  if($edit.Count -eq 0){$edit=@($all|Where-Object{(Visible $_)-and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Edit" -and $_.Current.BoundingRectangle.Width -gt 80}|Sort-Object{$_.Current.BoundingRectangle.Y} -Descending)}
  if($edit.Count -eq 0){throw "actual group composer not visible"}
  Pointer $edit[0].Current.BoundingRectangle
  # Replace any retained rejected input explicitly in the focused actual composer.
  [System.Windows.Forms.SendKeys]::SendWait("^a");Start-Sleep -Milliseconds 150
  Set-Clipboard -Value $words
  [System.Windows.Forms.SendKeys]::SendWait("^v");Start-Sleep -Milliseconds 500
  Shot "$label-typed";Click-Key "group-send" "$label-sent"
}
function Count-Calls([int]$expected){
  $count=python -c "import json,pathlib; p=pathlib.Path('group-model.jsonl'); print(sum(json.loads(x)['event']=='request' for x in p.read_text().splitlines()) if p.exists() else 0)"
  if([int]$count -ne $expected){throw "expected $expected actual provider requests, got $count"}
}
function Verify-Notch-Cap {
  $node=$null
  foreach($n in 1..12){
    [W]::SetCursorPos([int]([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width/2),1)|Out-Null
    Start-Sleep -Milliseconds 800
    $w=[W]::Notch();if($w -eq [IntPtr]::Zero){continue}
    $root=[System.Windows.Automation.AutomationElement]::FromHandle($w)
    $all=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
    $matches=@($all|Where-Object{($_.Current.Name -like "*3-hop limit reached*") -and (-not $_.Current.IsOffscreen)})
    if($matches.Count){$node=@($all|Where-Object{$_.Current.AutomationId -eq "notch-group-open" -and -not $_.Current.IsOffscreen})[0];if($node){break}}
  }
  if(-not $node){throw "actual Notch group cap warning/open control not visible"}
  $bounds=$root.Current.BoundingRectangle
  $bitmap=[System.Drawing.Bitmap]::new([int]$bounds.Width,[int]$bounds.Height)
  $g=[System.Drawing.Graphics]::FromImage($bitmap)
  try{$g.CopyFromScreen([int]$bounds.X,[int]$bounds.Y,0,0,$bitmap.Size);$bitmap.Save((Join-Path $PWD "group-notch-cap.png"))}finally{$g.Dispose();$bitmap.Dispose()}
  Pointer $node.Current.BoundingRectangle;Start-Sleep -Seconds 1
  "PASS actual Notch group cap and Open group"
}
try{
  Py "init" $source
  $installer=Start-Process $Setup -ArgumentList "/S" -Wait -PassThru
  if($installer.ExitCode -ne 0){throw "installer exit $($installer.ExitCode)"}
  Start-Sleep -Seconds 4;Stop-Vestra
  if(-not(Test-Path $app)){throw "exact app not installed"}
  Get-FileHash $app -Algorithm SHA256
  Open-App $source "home";Stop-Vestra;Py "seed" $source
  $script:model=Start-Process python -ArgumentList "check/group-model.py" -PassThru -RedirectStandardOutput group-model.txt -RedirectStandardError group-model-errors.txt -WindowStyle Hidden
  Start-Sleep -Seconds 2;if($script:model.HasExited){throw "synthetic model not available"}
  Open-App $source "assistant";Py "baseline" $source
  Click-Key "bot-group-open" "group-setup"
  foreach($id in @(0,21,22,23)){Click-Key "group-member-$id" "select-$id"}
  Click-Key "bot-group-create" "group-created"
  Wait-Group "created";Count-Calls 0
  Group-Ask "@#21 C06_TASK" "c06-task";Wait-Group "done:1";Count-Calls 1
  Py "c06-assert" $source "before-task"
  Group-Ask "iya" "c06-typed-yes";Start-Sleep -Seconds 1;Count-Calls 1
  Py "c06-assert" $source "before-task"
  Click-Key "group-workspace-accept" "c06-task-accept";Py "c06-assert" $source "task";Count-Calls 1
  Group-Ask "@#21 C06_NOTE" "c06-note";Wait-Group "done:2";Count-Calls 2
  Py "c06-assert" $source "before-note"
  Click-Key "group-workspace-accept" "c06-note-accept";Py "c06-assert" $source "note"
  Group-Ask "C06_REJECT" "c06-reject";Wait-Group "done:3";Count-Calls 3
  Click-Key "group-workspace-reject" "c06-rejected";Py "c06-assert" $source "reject"
  Group-Ask "C06_STOP" "c06-stop";Wait-Group "done:4";Count-Calls 4
  Click-Key "group-stop" "c06-stopped";Py "c06-assert" $source "stop";Click-Key "group-pause" "c06-resume"
  Group-Ask "C06_DISJOINT" "c06-disjoint-parent";Wait-Group "done:5";Count-Calls 5
  Click-Key "group-handoff-accept" "c06-disjoint-child";Wait-Group "done:6";Count-Calls 6
  Py "c06-assert" $source "disjoint"
  Group-Ask "@#23 C06_OFF" "c06-off";Wait-Group "done:7";Count-Calls 7
  Py "c06-assert" $source "off"
  Group-Ask "C06_BAD" "c06-bad";Wait-Group "done:8";Count-Calls 8
  Py "c06-assert" $source "bad"
  Group-Ask "C06_STALE" "c06-stale";Wait-Group "done:9";Count-Calls 9
  # Actual card is visible before the synthetic other-window project change.
  $null=By-Key "group-workspace-accept" "c06-stale-visible";Py "archive-live" $source
  Click-Key "group-workspace-accept" "c06-stale-click";Py "c06-assert" $source "stale"
  Group-Ask "@#22 C06_PENDING" "c06-pending";Wait-Group "done:10";Count-Calls 10
  Py "c06-assert" $source "pending";$null=By-Key "group-workspace-accept" "c06-pending-visible"
  Stop-Vestra;Open-App $source "assistant";Click-Key "bot-group-open" "c06-reopened";Start-Sleep -Seconds 2
  $remaining=Controls "c06-restarted";if(@($remaining|Where-Object{$_.Current.AutomationId -eq "group-workspace-accept" -and (Visible $_)}).Count){throw "copied pending card retained authority after restart"}
  Py "c06-assert" $source "interrupted";Count-Calls 10
  "PASS actual group task/note card Accept, typed yes inert, Reject, Stop, disjoint/off/malformed/stale scope denial and restart interruption; exact two local items only"|Tee-Object group-uat.txt
}finally{
  Stop-Vestra
  if($script:model -and !$script:model.HasExited){Stop-Process -Id $script:model.Id -Force}
}

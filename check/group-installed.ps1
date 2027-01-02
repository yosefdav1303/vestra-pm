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
$source=Join-Path $env:RUNNER_TEMP ("vestra-group-427-"+[guid]::NewGuid())
$env:VESTRA_WORKSPACE_ROOT=$source
$env:VESTRA_LANG="en"
$script:model=$null
function Py([string]$phase,[string]$root) {
  python check/group-fixture.py $phase $root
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
  Pointer $edit[0].Current.BoundingRectangle;Set-Clipboard -Value $words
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
  if((Get-FileHash $app -Algorithm SHA256).Hash -ne "EC010B61DC407A2E3B9AF756E251DAC3A222F4FD327ADE1A66262946FF74B51A"){throw "wrong exact installed executable"}
  Get-FileHash $app -Algorithm SHA256
  Open-App $source "home";Stop-Vestra;Py "seed" $source
  $script:model=Start-Process python -ArgumentList "check/group-model.py" -PassThru -RedirectStandardOutput group-model.txt -RedirectStandardError group-model-errors.txt -WindowStyle Hidden
  Start-Sleep -Seconds 2;if($script:model.HasExited){throw "synthetic model not available"}
  Open-App $source "assistant";Py "baseline" $source
  Click-Key "bot-group-open" "group-setup"
  foreach($id in @(0,21,22,23)){Click-Key "group-member-$id" "select-$id"}
  Click-Key "bot-group-create" "group-created"
  Wait-Group "created";Count-Calls 0
  $responseWatch=[Diagnostics.Stopwatch]::StartNew()
  Group-Ask "GROUP_START" "start";Wait-Group "done:1";Count-Calls 1
  # UIA queries do not interact with the application; the idle host must
  # surface the pending review without any extra click, scroll, or key.
  $null=By-Key "group-handoff-accept" "idle-completion"
  $responseWatch.Stop()
  if($responseWatch.Elapsed.TotalSeconds -gt 12){throw "idle group completion did not become visible within 12 seconds"}
  "PASS idle group completion visibility after $($responseWatch.Elapsed.TotalMilliseconds)ms"
  Start-Sleep -Seconds 2;Count-Calls 1
  foreach($n in 2..4){
    Click-Key "group-handoff-accept" "accept-$n";Wait-Group "done:$n";Count-Calls $n
    Start-Sleep -Milliseconds 800;Count-Calls $n
  }
  Wait-Group "capped";Count-Calls 4;Shot "cap";Verify-Notch-Cap;Count-Calls 4
  Click-Key "group-handoff-accept" "fresh-continue";Wait-Group "done:5";Count-Calls 5;Py "chain" $source
  Group-Ask "DELAY_STOP" "delay-stop";Wait-Group "call:DELAY_STOP"
  $workers=@(Get-CimInstance Win32_Process -Filter "Name='Vestra.exe'"|Where-Object{$_.CommandLine -like "*--vestra-group-worker*"})
  if($workers.Count -ne 1){throw "actual model-only child absent or duplicated"}
  $node=By-Key "group-stop" "stop-real";$r=$node.Current.BoundingRectangle
  [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null;Start-Sleep -Milliseconds 100
  $click=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 20;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  Wait-Group "stopped"
  python check/group-fixture.py stop $source $click
  if($LASTEXITCODE -ne 0){throw "actual worker stop contract failed"}
  Shot "stopped";if(Get-Process -Id $workers[0].ProcessId -ErrorAction SilentlyContinue){throw "stopped group worker remained running"}
  Count-Calls 6;Click-Key "group-pause" "resume"
  Group-Ask "DELAY_RESTART" "restart-running";Wait-Group "call:DELAY_RESTART"
  Group-Ask "SHOULD_NOT_REPLAY" "restart-queued";Wait-Group "queued";Count-Calls 7
  $worker=@(Get-CimInstance Win32_Process -Filter "Name='Vestra.exe'"|Where-Object{$_.CommandLine -like "*--vestra-group-worker*"})
  if($worker.Count -ne 1){throw "missing actual restart worker"}
  $owners=@(Get-Process Vestra|Where-Object{$_.Id -ne $worker[0].ProcessId});$owners|Stop-Process -Force
  Start-Sleep -Milliseconds 800
  if(Get-Process -Id $worker[0].ProcessId -ErrorAction SilentlyContinue){throw "group child survived forced Main exit"}
  Open-App $source "assistant";Click-Key "bot-group-open" "group-reopened";Wait-Group "held";Start-Sleep -Seconds 4
  Py "restart" $source;Count-Calls 7
  "PASS actual installed group stable identities, scoped roles, sequential handoffs, hard cap, explicit Continue, actual Stop socket disconnect, restart no replay"|Tee-Object group-uat.txt
}finally{
  Stop-Vestra
  if($script:model -and !$script:model.HasExited){Stop-Process -Id $script:model.Id -Force}
}

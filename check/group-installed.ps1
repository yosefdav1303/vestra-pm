param([string]$Setup,[string]$LegacySetup)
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
$source=Join-Path $env:RUNNER_TEMP ("vestra-group-441-"+[guid]::NewGuid())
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
    $ok=python check/group-fixture.py wait $script:root $condition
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

function Task-ID([string]$root,[string]$title){
  $id=python check/group-fixture.py source-id $root $title
  if($LASTEXITCODE -ne 0){throw "missing exact source item"}
  return [int]$id
}
function Verify-Task-Link([int]$id,[bool]$present,[string]$label){
  Scroll $true
  $found=$false
  for($i=0;$i -lt 12;$i++){
    $all=Controls "$label-$i";$row=@($all|Where-Object{$_.Current.AutomationId -eq "m2-task-assign-$id" -and (Visible $_)})
    if($row.Count){$found=$true;break}
    Scroll $false
  }
  if(-not $found){throw "exact Task row $id absent"}
  $all=Controls "$label-task"
  $links=@($all|Where-Object{$_.Current.AutomationId -eq "m2-task-source-group-$id"})
  if($present -and !$links.Count){throw "missing verified source link $id"}
  if(!$present -and $links.Count){throw "invalid source link $id"}
  Shot $label
}
function Open-Exact-Source([int]$id,[int]$job,[string]$label){
  Press-Control "m2-task-source-group-$id" "__exact_key_only__" "$label-click"
  $null=By-Key "group-source-focus-$job" "$label-focus"
  Shot "$label-focus";"PASS actual Task $id source focused exact Group job $job"
}
try{
  Py "init" $source
  $installer=Start-Process $LegacySetup -ArgumentList "/S" -Wait -PassThru
  if($installer.ExitCode -ne 0){throw "legacy installer exit $($installer.ExitCode)"}
  Start-Sleep -Seconds 4;Stop-Vestra
  if(-not(Test-Path $app)){throw "exact legacy app not installed"}
  $legacyHash=(Get-FileHash $app -Algorithm SHA256).Hash
  if($legacyHash -ne "467C1EA1B82CC04DE2FC30165D2FDA4B0301DC194371A1D7ACFDBC58466DF81A"){throw "wrong legacy installed binary"}
  "Verified actual legacy executable $legacyHash"
  Open-App $source "home";Stop-Vestra;Py "seed" $source
  $script:model=Start-Process python -ArgumentList "check/group-model.py" -PassThru -RedirectStandardOutput group-model.txt -RedirectStandardError group-model-errors.txt -WindowStyle Hidden
  Start-Sleep -Seconds 2;if($script:model.HasExited){throw "synthetic model not available"}
  Open-App $source "assistant";Py "baseline" $source
  Click-Key "bot-group-open" "rootpin-setup"
  foreach($id in @(0,21,22,23)){Click-Key "group-member-$id" "select-$id"}
  Click-Key "bot-group-create" "rootpin-created";Wait-Group "created";Count-Calls 0
  Group-Ask "@#21 ROOTPIN_LEGACY" "legacy-create";Wait-Group "done:1";Count-Calls 1
  Click-Key "group-workspace-accept" "legacy-accept";Py "rootpin" $source "legacy"
  Stop-Vestra
  $installer=Start-Process $Setup -ArgumentList "/S" -Wait -PassThru
  if($installer.ExitCode -ne 0){throw "candidate installer exit $($installer.ExitCode)"}
  Start-Sleep -Seconds 4;Stop-Vestra
  if(-not(Test-Path $app)){throw "candidate app missing"}
  $candidateHash=(Get-FileHash $app -Algorithm SHA256).Hash
  if($candidateHash -eq $legacyHash){throw "same-version installer did not upgrade executable"}
  "Verified candidate installed executable $candidateHash"
  Open-App $source "assistant";Click-Key "bot-group-open" "upgraded-rootpin";Py "rootpin" $source "legacy-upgrade";Count-Calls 1
  Group-Ask "@#21 ROOTPIN_SOURCE" "new-source";Wait-Group "done:2";Count-Calls 2
  Py "rootpin" $source "source-pending";Click-Key "group-workspace-accept" "new-source-accept";Py "rootpin" $source "source-accepted"
  $legacyID=Task-ID $source "ROOTPIN legacy task";$sourceID=Task-ID $source "ROOTPIN source task"
  Click-Key "bot-m2-tasks" "tasks-source"
  Verify-Task-Link $legacyID $false "legacy-no-link"
  Verify-Task-Link $sourceID $true "source-linked"
  Open-Exact-Source $sourceID 2 "source"
  Click-Key "bot-m2-tasks" "tasks-before-tamper"
  Py "source-tamper" $source "ROOTPIN source task"
  Click-Key "bot-group-open" "tampered-refresh-group";Click-Key "bot-m2-tasks" "tampered-refresh-tasks"
  Verify-Task-Link $sourceID $false "tampered-no-link"
  Py "source-untamper" $source "ROOTPIN source task"
  Click-Key "bot-group-open" "restored-refresh-group";Click-Key "bot-m2-tasks" "restored-refresh-tasks"
  Verify-Task-Link $sourceID $true "restored-link"
  Open-Exact-Source $sourceID 2 "restored-source"
  Count-Calls 2
  Group-Ask "@#21 ROOTPIN_PENDING" "pending-source";Wait-Group "done:3";Count-Calls 3
  $null=By-Key "group-workspace-accept" "pending-source-visible";Py "rootpin" $source "before-restore"
  # Actual switcher, workspace Settings and native Backup/Restore UI; keep
  # the original app alive with the unconsumed group card until snapshot.
  Click-Key "app-switch" "switch-menu";Click-Key "switch-vestra" "switch-workspace"
  Press-Control "Settings" "Settings" "settings"
  Press-Control "set-nav-5" "Backup & restore" "backup-settings"
  Press-Control "set-backup-now" "Back up now" "snapshot"
  Press-Control "set-backup-advanced" "Advanced restore, import, and recovery" "advanced"
  $prior=@(Get-ChildItem $source -Directory -Filter "Restored-*"|ForEach-Object{$_.FullName})
  Press-Control "set-point-restore-0" "Restore" "snapshot-restore"
  $created=@(Get-ChildItem $source -Directory -Filter "Restored-*"|Where-Object{$prior -notcontains $_.FullName})
  if($created.Count -ne 1){throw "expected exactly one newly restored root"}
  $restored=$created[0].FullName
  Py "rootpin" $source "source-unchanged"
  Stop-Vestra;Open-App $restored "assistant";Click-Key "bot-group-open" "fork-open"
  $all=Controls "fork-interrupted";if(@($all|Where-Object{$_.Current.AutomationId -eq "group-workspace-accept" -and (Visible $_)}).Count){throw "restored pending group authority still visible"}
  Py "rootpin" $restored "fork-interrupted";Count-Calls 3
  Group-Ask "@#21 ROOTPIN_FORK" "fork-new";Wait-Group "done:4";Count-Calls 4
  Click-Key "group-workspace-accept" "fork-new-accept";Py "rootpin" $restored "fork-accepted"
  $forkID=Task-ID $restored "ROOTPIN fork task"
  Click-Key "bot-m2-tasks" "fork-tasks"
  Verify-Task-Link $legacyID $false "fork-legacy-no-link"
  Verify-Task-Link $sourceID $false "fork-source-no-link"
  Verify-Task-Link $forkID $true "fork-fresh-link"
  Open-Exact-Source $forkID 4 "fork-fresh-source"
  Py "rootpin" $source "source-unchanged";Count-Calls 4
  "PASS actual installed legacy #433 upgrade, new root-pinned Task receipt, snapshot restore pending interruption, fresh fork receipt different root same room, source unchanged"|Tee-Object group-uat.txt
}finally{
  Stop-Vestra
  if($script:model -and !$script:model.HasExited){Stop-Process -Id $script:model.Id -Force}
}

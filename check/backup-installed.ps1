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
$source=Join-Path $env:RUNNER_TEMP ("vestra-backup-419-"+[guid]::NewGuid())
$env:VESTRA_WORKSPACE_ROOT=$source
$env:VESTRA_LANG="en"
$script:model=$null
function Py([string]$phase,[string]$root) {
  python check/backup-fixture.py $phase $root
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
  try{$g.CopyFromScreen($script:x,$script:y,0,0,$bitmap.Size);$bitmap.Save((Join-Path $PWD "backup-$label.png"))}
  finally{$g.Dispose();$bitmap.Dispose()}
}
function Controls([string]$label) {
  $w=[W]::Main();if($w -eq [IntPtr]::Zero){throw "no app window"}
  $win=[System.Windows.Automation.AutomationElement]::FromHandle($w)
  $all=$win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $all|ForEach-Object{"$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)"}|Set-Content "backup-controls-$label.txt"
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
function Roots([string]$parent,[string]$prefix){
  return @(Get-ChildItem -LiteralPath $parent -Directory -ErrorAction SilentlyContinue|Where-Object{$_.Name.StartsWith($prefix)}|ForEach-Object{$_.FullName})
}
function New-Root([string]$parent,[string]$prefix,$before){
  foreach($i in 1..25){
    $new=@(Roots $parent $prefix|Where-Object{$before -notcontains $_})
    if($new.Count -eq 1){Start-Sleep -Seconds 2;return $new[0]}
    if($new.Count -gt 1){throw "multiple new $prefix outputs"}
    Start-Sleep -Seconds 1
  }
  Shot "no-output";throw "expected one fresh $prefix output"
}
function Choose-Database([string]$path) {
  Press-Control "set-restore-file" "Choose backup file" "file-chooser"
  Start-Sleep -Seconds 2
  # The real Windows Open file dialog, not a direct callback.
  $class=[W]::ForegroundClass()
  if([W]::GetForegroundWindow() -eq [W]::Main() -or $class -notin @("#32770","CabinetWClass")){throw "native file picker did not open (foreground class $class)"}
  Set-Clipboard -Value $path
  [System.Windows.Forms.SendKeys]::SendWait("%n");Start-Sleep -Milliseconds 300
  [System.Windows.Forms.SendKeys]::SendWait("^a");Start-Sleep -Milliseconds 100
  [System.Windows.Forms.SendKeys]::SendWait("^v");Start-Sleep -Milliseconds 300
  [System.Windows.Forms.SendKeys]::SendWait("{ENTER}")
  Start-Sleep -Seconds 3
}
function Verify-Rejected([string]$label,$before){
  Start-Sleep -Seconds 2
  $after=@(Roots $source "Restored-")
  if($after.Count -ne $before.Count){throw "$label created an unexpected restore root"}
  foreach($p in $after){if($before -notcontains $p){throw "$label altered restored destinations"}}
  Scroll $true;Scroll $true
  Shot "$label-error"
  $all=Controls "$label-error"
  $errors=@($all|Where-Object{($_.Current.Name -like "*unverified, linked, or unexpected file path*") -and (Visible $_)})
  if($errors.Count -eq 0){throw "$label refused output but explicit error was not visible in accessibility tree"}
  "PASS installed explicit refusal of $label"
}
function Ask([string]$words,[string]$label){
  $all=Controls "$label-before"
  $edit=@($all|Where-Object{(Visible $_)-and($_.Current.AutomationId -eq "chat-input" -or $_.Current.Name -like "Ask a follow-up*" -or $_.Current.Name -like "Write work for*")})
  if($edit.Count -eq 0){
    $edit=@($all|Where-Object{(Visible $_)-and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Edit" -and $_.Current.BoundingRectangle.Width -gt 100}|Sort-Object{$_.Current.BoundingRectangle.Y} -Descending)
  }
  if($edit.Count -gt 0){
    "Composer edit name=$($edit[0].Current.Name) id=$($edit[0].Current.AutomationId) rect=$($edit[0].Current.BoundingRectangle)"
    Pointer $edit[0].Current.BoundingRectangle
  }
  else {
    # Same pointer fallback used by prior installed native Composer QA:
    # the real editable message area is immediately left of visible Send.
    $send=@($all|Where-Object{(Visible $_)-and $_.Current.Name -eq "Send"})
    if($send.Count -eq 0){throw "actual composer and Send control not visible"}
    $r=$send[0].Current.BoundingRectangle
    [W]::SetCursorPos([int]($r.X-180),[int]($r.Y+$r.Height/2))|Out-Null
    Start-Sleep -Milliseconds 300;[W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  }
  [System.Windows.Forms.SendKeys]::SendWait($words);Start-Sleep -Milliseconds 600
  Shot "$label-typed"
  [System.Windows.Forms.SendKeys]::SendWait("{ENTER}");Start-Sleep -Seconds 3
  Shot "$label-sent"
  $null=Controls "$label-sent"
  # Verify the actual native composer persisted the user message before waiting for provider.
  $db=Join-Path $script:root ".vestra\workspace.db"
  $asked=python -c "import sqlite3,json,sys; r=sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',('native.chats',)).fetchone(); print(int(r is not None and any(mine and sys.argv[2] == words for c in json.loads(r[0]).get('chats',[]) for mine,words in c['turns'])))" $db $words
  if($LASTEXITCODE -ne 0 -or [int]$asked -ne 1){throw "native composer did not persist exact synthetic user message"}
}
function Wait-Reply([string]$root,[string]$marker){
  $db=Join-Path $root ".vestra\workspace.db"
  foreach($i in 1..35){
    $found=python -c "import sqlite3,json,sys; r=sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',('native.chats',)).fetchone(); print(int(r is not None and any(not mine and sys.argv[2] in words for c in json.loads(r[0]).get('chats',[]) for mine,words in c['turns'])))" $db $marker
    if($LASTEXITCODE -ne 0){throw "history check failed"}
    if([int]$found -eq 1){Start-Sleep -Seconds 3;return}
    Start-Sleep -Seconds 2
  }
  Shot "reply-timeout";$null=Controls "reply-timeout"
  python -c "import sqlite3,json,sys; r=sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',('native.chats',)).fetchone(); print(json.dumps(json.loads(r[0])['chats'][0]['turns']))" $db
  throw "missing synthetic reply $marker"
}
try{
  Py "init" $source
  $installer=Start-Process $Setup -ArgumentList "/S" -Wait -PassThru
  if($installer.ExitCode -ne 0){throw "installer exit $($installer.ExitCode)"}
  Start-Sleep -Seconds 4;Stop-Vestra
  if(-not(Test-Path $app)){throw "exact app not installed"}
  Get-FileHash $app -Algorithm SHA256
  Open-App $source "settings" # real app initializes this exact isolated DB
  Stop-Vestra;Py "seed" $source
  Open-App $source "settings"
  Press-Control "set-nav-5" "Backup & restore" "settings-backup"
  Py "baseline" $source
  Py "seed-hold" $source
  $before=@(Roots (Join-Path $source "Exports") "Workspace-")
  Press-Control "set-backup-export" "Back up & export" "portable-copy"
  $portable=New-Root (Join-Path $source "Exports") "Workspace-" $before
  Py "verify" $portable;Py "verify" $source
  Press-Control "set-backup-now" "Back up now" "snapshot"
  $snapshots=@(Get-ChildItem (Join-Path $source ".vestra\backups") -Filter "snapshot-*.db")
  if($snapshots.Count -ne 1){throw "expected one manual synthetic snapshot, got $($snapshots.Count)"}
  $snapshot=$snapshots[0]
  Press-Control "set-backup-advanced" "Advanced restore, import, and recovery" "advanced"
  $before=@(Roots $source "Restored-")
  Press-Control "set-point-restore-0" "Restore" "snapshot-restore"
  $restored=New-Root $source "Restored-" $before
  Py "verify" $restored;Py "verify" $source
  $before=@(Roots $source "Restored-")
  Choose-Database (Join-Path $portable ".vestra\workspace.db")
  $selected=New-Root $source "Restored-" $before
  Py "verify" $selected;Py "verify" $source

  # Deliberately tamper only with synthetic companion test paths. The original
  # workspace file and all prior successful restore roots must remain intact.
  $companion=Join-Path $snapshot.DirectoryName ($snapshot.BaseName+"-files")
  $before=@(Roots $source "Restored-")
  "synthetic unlisted marker"|Set-Content (Join-Path $companion "unlisted.txt")
  Press-Control "set-point-restore-0" "Restore" "unlisted-attempt"
  Verify-Rejected "unlisted" $before
  Remove-Item -LiteralPath (Join-Path $companion "unlisted.txt")
  $outside=Join-Path $env:RUNNER_TEMP ("backup-outside-"+[guid]::NewGuid())
  New-Item -ItemType Directory -Path $outside|Out-Null
  "synthetic outside marker"|Set-Content (Join-Path $outside "backup-fixture.txt")
  $saved=Join-Path $env:RUNNER_TEMP ("backup-companion-save-"+[guid]::NewGuid())
  $files=Join-Path $companion "Files"
  Move-Item -LiteralPath $files -Destination $saved
  try{
    & cmd.exe /C mklink /J $files $outside
    if($LASTEXITCODE -ne 0){throw "synthetic junction setup failed"}
    Press-Control "set-point-restore-0" "Restore" "junction-attempt"
    Verify-Rejected "junction" $before
  }finally{
    if(Test-Path -LiteralPath $files){& cmd.exe /C rmdir $files}
    Move-Item -LiteralPath $saved -Destination $files
  }
  Py "verify" $source;Py "verify" $restored;Py "verify" $selected
  Stop-Vestra
  $script:model=Start-Process python -ArgumentList "check/backup-model.py" -PassThru -RedirectStandardOutput backup-model.txt -RedirectStandardError backup-model-errors.txt -WindowStyle Hidden
  Start-Sleep -Seconds 2
  if($script:model.HasExited){throw "synthetic localhost provider failed to start"}
  Open-App $restored "assistant"
  Py "verify" $restored
  Ask "Write a poem about rain after backup restore" "active-reopened"
  Wait-Reply $restored "QA STREAM RESTORED ACTIVE RESPONSE"
  Ask "Summarize vendor meeting after backup restore" "paused-reopened"
  Wait-Reply $restored "QA STREAM RESTORED PAUSED RESPONSE"
  Shot "restored-dispatch"
  Py "verify-dispatch" $restored
  Stop-Vestra
  Open-App $restored "assistant"
  Py "verify-dispatch" $restored
  Stop-Vestra;Py "verify" $source
  "PASS installed exact backup settings/pointer, portable and snapshot restore, source preservation, malicious path refusal, restored history/active+paused skill dispatch and restart"|Tee-Object backup-uat.txt
}finally{
  Stop-Vestra
  if($script:model -and !$script:model.HasExited){Stop-Process -Id $script:model.Id -Force}
}

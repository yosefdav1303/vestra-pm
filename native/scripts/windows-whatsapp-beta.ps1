# Installed Windows synthetic UAT; never run on a user's PC. No real pairing or outbound network.
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This synthetic smoke is restricted to GitHub Actions' }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices; public static class WaPointer {
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint dx,uint dy,uint data,UIntPtr extra);
private delegate bool InspectWindow(IntPtr hwnd,IntPtr data);
[DllImport("user32.dll")] private static extern bool EnumWindows(InspectWindow inspect,IntPtr data);
[DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr hwnd);
[DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr hwnd,out Rect rect);
[DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint pid);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd,int cmd);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
[StructLayout(LayoutKind.Sequential)] private struct Rect {public int left,top,right,bottom;}
[StructLayout(LayoutKind.Sequential)] private struct Point {public int x,y;}
[DllImport("user32.dll")] private static extern IntPtr WindowFromPoint(Point p);
public static uint PidAt(int x,int y){uint pid;GetWindowThreadProcessId(WindowFromPoint(new Point{x=x,y=y}),out pid);return pid;}
public static IntPtr Notch(uint pid,int center){
  IntPtr main=Main(pid),found=IntPtr.Zero;
  EnumWindows((w,d)=>{uint actual;GetWindowThreadProcessId(w,out actual);Rect r;
    if(w!=main&&actual==pid&&IsWindowVisible(w)&&GetWindowRect(w,out r)&&r.top==0&&r.bottom>0&&r.left<=center&&center<r.right){found=w;return false;}
    return true;},IntPtr.Zero);return found;
}
public static IntPtr Main(uint pid){
  IntPtr found=IntPtr.Zero;long largest=0;
  EnumWindows((w,d)=>{uint actual;GetWindowThreadProcessId(w,out actual);Rect r;
    if(actual==pid&&IsWindowVisible(w)&&GetWindowRect(w,out r)){
      int wide=r.right-r.left,tall=r.bottom-r.top;long area=(long)wide*tall;
      if(wide>=350&&tall>=250&&area>largest){found=w;largest=area;}
    }return true;},IntPtr.Zero);return found;
}
}
"@
$base = Join-Path $env:RUNNER_TEMP ('vestra-wa-' + [guid]::NewGuid().ToString('N'))
$root = Join-Path $base 'data'; $installed=Join-Path $base 'app'; $old=$env:VESTRA_WORKSPACE_ROOT
$script:proc=$null
$env:VESTRA_WORKSPACE_ROOT=$root
function Stop-Vestra { if($script:proc -and -not $script:proc.HasExited){Stop-Process -Id $script:proc.Id; $script:proc.WaitForExit()};$script:proc=$null }
function Start-Vestra([string]$arguments) { $script:proc=Start-Process (Join-Path $installed 'Vestra.exe') -ArgumentList $arguments -PassThru; Start-Sleep -Seconds 12; if($script:proc.HasExited){throw 'Installed Vestra exited'} }
function Root-Window {
  $until=(Get-Date).AddSeconds(25)
  do { $script:proc.Refresh(); $handle=[WaPointer]::Main([uint32]$script:proc.Id)
    if($handle -ne [IntPtr]::Zero){return [System.Windows.Automation.AutomationElement]::FromHandle($handle)}
    Start-Sleep -Milliseconds 250
  } while((Get-Date) -lt $until)
  throw 'Installed main window was not available (no large visible window belonging to exact process)'
}
function Find-Named([string]$name) {
  $rootWindow=Root-Window; $condition=[System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty,$name)
  @($rootWindow.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition) | Where-Object {-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 1 -and $_.Current.BoundingRectangle.Height -gt 1})
}
function Wait-Named([string]$name) {
  $until=(Get-Date).AddSeconds(12)
  do { $matches=@(Find-Named $name);if($matches.Count -gt 0){return $matches};Start-Sleep -Milliseconds 300 } while((Get-Date) -lt $until)
  @()
}
function Click-Element($element) {
  if(-not $element){throw 'Expected visible UI control missing'}
  $rect=$element.Current.BoundingRectangle;$screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $x=[int]($rect.X+$rect.Width/2);$y=[int]($rect.Y+$rect.Height/2)
  if(-not $screen.Contains($x,$y)){throw "Control centre outside visible desktop: $($element.Current.Name) $rect"}
  [WaPointer]::SetCursorPos($x,$y)|Out-Null;Start-Sleep -Milliseconds 250
  if([WaPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw "Control obscured by another process: $($element.Current.Name) $rect"}
  [WaPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 100;[WaPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Seconds 1
}
function Snapshot-UI([string]$name) {
  Shot $name
  $main=Root-Window
  $nodes=@($main.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object {
    try {[ordered]@{name=$_.Current.Name;type=$_.Current.ControlType.ProgrammaticName;offscreen=$_.Current.IsOffscreen;rectangle=$_.Current.BoundingRectangle.ToString()}}catch{}
  })
  [ordered]@{pid=$script:proc.Id;main=$main.Current.Name;window=$main.Current.BoundingRectangle.ToString();nodes=$nodes}|ConvertTo-Json -Depth 5 | Set-Content (Join-Path 'shots' "${name}-ui.json") -Encoding utf8
  "UI snapshot ${name}: PID $($script:proc.Id) main $($main.Current.Name) $($main.Current.BoundingRectangle) visible names: $((@($nodes|Where-Object{-not $_.offscreen}|ForEach-Object{$_.name})|Select-Object -First 50) -join ' | ')"
}
function Open-WhatsAppSettings([string]$phase) {
  $main=Root-Window;$handle=[WaPointer]::Main([uint32]$script:proc.Id)
  if($handle -eq [IntPtr]::Zero){throw 'Missing actual main HWND'}
  [WaPointer]::ShowWindow($handle,3)|Out-Null;[WaPointer]::SetForegroundWindow($handle)|Out-Null;Start-Sleep -Seconds 2
  Snapshot-UI "whatsapp-${phase}-before-settings"
  # Use the actual sidebar control, not a CLI hint which may not select the page.
  $sidebar=@(Wait-Named 'Settings' | Where-Object {$_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button})
  if($sidebar.Count -lt 1){throw 'Visible Settings sidebar button missing in exact main window; see diagnostic screenshot/UI tree'}
  Click-Element $sidebar[0]
  Snapshot-UI "whatsapp-${phase}-after-settings"
  $nav=@(Wait-Named 'WhatsApp Beta' | Where-Object {$_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button})
  if($nav.Count -lt 1){throw 'WhatsApp Settings section missing after actual Settings sidebar click; see diagnostic screenshot/UI tree'}
  Click-Element $nav[0];Snapshot-UI "whatsapp-${phase}-default-off"
}
function Shot([string]$name) {
  $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;$bmp=[System.Drawing.Bitmap]::new($screen.Width,$screen.Height);$g=[System.Drawing.Graphics]::FromImage($bmp)
  try{$g.CopyFromScreen($screen.Location,[System.Drawing.Point]::Empty,$screen.Size);$bmp.Save((Join-Path 'shots' "$name.png"))}finally{$g.Dispose();$bmp.Dispose()}
}
function Find-NotchNamed([string]$name) {
  $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $handle=[WaPointer]::Notch([uint32]$script:proc.Id,[int]($screen.X+$screen.Width/2))
  if($handle -eq [IntPtr]::Zero){return @()}
  $window=[System.Windows.Automation.AutomationElement]::FromHandle($handle)
  $condition=[System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty,$name)
  @($window.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 1 -and $_.Current.BoundingRectangle.Height -gt 1})
}
function Wait-NotchNamed([string]$name) {
  $until=(Get-Date).AddSeconds(20)
  do { $found=@(Find-NotchNamed $name);if($found.Count){return $found};Start-Sleep -Milliseconds 250 } while((Get-Date) -lt $until)
  @()
}
function Snapshot-Notch([string]$name) {
  Shot $name
  $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $handle=[WaPointer]::Notch([uint32]$script:proc.Id,[int]($screen.X+$screen.Width/2))
  if($handle -eq [IntPtr]::Zero){throw 'Visible Notch HWND missing'}
  $window=[System.Windows.Automation.AutomationElement]::FromHandle($handle)
  $nodes=@($window.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)|ForEach-Object{try{[ordered]@{name=$_.Current.Name;type=$_.Current.ControlType.ProgrammaticName;offscreen=$_.Current.IsOffscreen;rectangle=$_.Current.BoundingRectangle.ToString()}}catch{}})
  [ordered]@{pid=$script:proc.Id;window=$window.Current.BoundingRectangle.ToString();nodes=$nodes}|ConvertTo-Json -Depth 5|Set-Content (Join-Path shots "${name}-ui.json") -Encoding utf8
  $nodes
}
function Enabled-Value {
  $read=@'
import sqlite3,sys
d=sqlite3.connect(sys.argv[1]); r=d.execute("SELECT value FROM settings WHERE key='whatsapp.beta.enabled'").fetchone(); print(r[0] if r else 'missing')
'@
  python -c $read $db
}
try {
  New-Item -ItemType Directory -Path $base,$root,$installed -Force|Out-Null
  New-Item -ItemType Directory -Path shots -Force|Out-Null
  $installer=@(Get-ChildItem native\Vestra_*_x64-setup.exe);if($installer.Count -ne 1){throw 'Expected one exact installer'}
  $install=Start-Process $installer[0].FullName -ArgumentList "/S /D=$installed" -Wait -PassThru;if($install.ExitCode -ne 0){throw 'Installer failed'}
  $app=Join-Path $installed 'Vestra.exe';$built='native\target\release\vestra-native.exe'
  if((Get-FileHash $app -Algorithm SHA256).Hash -ne (Get-FileHash $built -Algorithm SHA256).Hash){throw 'Installed application binary differs from exact build'}
  $bundle=Join-Path $installed 'whatsapp-sidecar';$stage=Join-Path $PWD 'native\whatsapp-stage'
  $manifest=Get-Content (Join-Path $stage 'bundle.sha256.json') -Raw|ConvertFrom-Json
  if((Get-FileHash (Join-Path $bundle 'bundle.sha256.json')).Hash -ne (Get-FileHash (Join-Path $stage 'bundle.sha256.json')).Hash){throw 'Installed manifest mismatch'}
  foreach($item in $manifest){$path=Join-Path $bundle $item.path;if(-not (Test-Path $path -PathType Leaf) -or (Get-Item $path).Length -ne $item.size -or (Get-FileHash $path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $item.sha256){throw "Installed bundle mismatch: $($item.path)"}}
  $node=Join-Path $bundle 'node.exe';if((& $node --version) -ne 'v24.24.0'){throw 'Installed runtime mismatch'}
  $response='{"type":"stop"}' | & $node (Join-Path $bundle 'bridge.mjs');if($LASTEXITCODE -ne 0 -or ($response|ConvertFrom-Json).type -ne 'stopped'){throw 'Offline installed bridge import/stop failed'}
  Copy-Item (Join-Path $bundle 'bundle.sha256.json') 'shots\whatsapp-bundle.sha256.json'
  "Actual installed bundle verified: $($manifest.Count) files, manifest SHA $((Get-FileHash (Join-Path $bundle 'bundle.sha256.json') -Algorithm SHA256).Hash), node SHA $((Get-FileHash $node -Algorithm SHA256).Hash), installed executable SHA $((Get-FileHash $app -Algorithm SHA256).Hash), setup SHA $((Get-FileHash $installer[0].FullName -Algorithm SHA256).Hash), offline bridge import/stop PASS"|Tee-Object -FilePath shots\whatsapp-bundle-verification.txt
  foreach($folder in @('Notes','Projects','Files','Exports','.vestra')){New-Item -ItemType Directory -Path (Join-Path $root $folder)|Out-Null}
  $db=Join-Path $root '.vestra\workspace.db';python -c "import sqlite3,sys; sqlite3.connect(sys.argv[1]).close()" $db
  Start-Vestra '--autostart';Stop-Vestra
  $seed=@'
import sqlite3,sys
c=sqlite3.connect(sys.argv[1]); assert c.execute('select max(version) from schema_migrations').fetchone()[0]>0
for k,v in [('native.onboarded','1'),('native.name','Synthetic WhatsApp UAT'),('native.language','en'),('notch.hidden','true')]: c.execute('insert into settings(key,value,updated_at) values(?,?,0) on conflict(key) do update set value=excluded.value',(k,v))
c.commit(); print('Synthetic installed workspace schema/onboarding marker verified',c.execute('select max(version) from schema_migrations').fetchone()[0])
'@
  python -c $seed $db;if($LASTEXITCODE -ne 0){throw 'Fixture seed failed'}
  Start-Vestra 'settings';Open-WhatsAppSettings 'first'
  if((Enabled-Value) -eq 'true' -or @(Find-Named 'Pair').Count -ne 0){throw 'Fresh workspace beta not off'}
  # Only the actual switch can have a TogglePattern; the sidebar label and heading share a name.
  $switch=$null;foreach($candidate in @(Find-Named 'WhatsApp Beta')){try{$null=$candidate.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern);$switch=$candidate;break}catch{}}
  if(-not $switch){throw 'Accessible WhatsApp Beta switch not found'};Click-Element $switch
  if((Enabled-Value) -ne 'true'){throw 'Actual opt-in did not persist'}
  $mode=@(Wait-Named 'Dedicated number');if($mode.Count -lt 1){throw 'Dedicated mode missing'};Click-Element $mode[0]
  if(@(Wait-Named 'Pair').Count -lt 1){throw 'Pair action missing after explicit opt-in/mode'};Snapshot-UI 'whatsapp-beta-armed-not-paired'
  if(Get-CimInstance Win32_Process -Filter "Name='node.exe'"|Where-Object {$_.ExecutablePath -eq $node}){throw 'Sidecar started before Pair'}
  if(Test-Path (Join-Path $root '.vestra\whatsapp-beta-auth.enc')){throw 'Auth unexpectedly created'}
  $switch=$null;foreach($candidate in @(Find-Named 'WhatsApp Beta')){try{$null=$candidate.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern);$switch=$candidate;break}catch{}}
  Click-Element $switch;if((Enabled-Value) -ne 'false'){throw 'Actual toggle off failed'}
  Stop-Vestra;Start-Vestra 'settings';if((Enabled-Value) -ne 'false'){throw 'Opt-out was not retained'};Open-WhatsAppSettings 'restart';if(@(Find-Named 'Pair').Count -ne 0){throw 'Pair unexpectedly visible after opted-out restart'};Snapshot-UI 'whatsapp-beta-after-restart'
  "Installed bundle SHA $((Get-FileHash (Join-Path $bundle 'bundle.sha256.json')).Hash); $($manifest.Count) exact files verified; default OFF, explicit opt-in mode, no account pairing or sidecar until Pair, persisted opt-out PASS"|Tee-Object -FilePath shots\whatsapp-beta-uat.txt
  # The actual installed application and original bundle have already passed strict hashes.
  # Copy the installation to a separate disposable fixture. Never mutate the installer/stage,
  # and never run Pair with the original network-capable bridge.
  Stop-Vestra
  $originalBridge=Join-Path $bundle 'bridge.mjs'
  $originalBridgeHash=(Get-FileHash $originalBridge -Algorithm SHA256).Hash
  $testInstall=Join-Path $base 'owner-synthetic-app'
  Copy-Item $installed $testInstall -Recurse
  $installed=$testInstall
  $fixture=Join-Path $PWD 'native\whatsapp-sidecar\owner-uat-fixture.mjs'
  $fixtureBridge=Join-Path $installed 'whatsapp-sidecar\bridge.mjs'
  Copy-Item $fixture $fixtureBridge -Force
  if((Get-FileHash $fixtureBridge).Hash -ne (Get-FileHash $fixture).Hash -or (Get-FileHash (Join-Path $installed 'Vestra.exe')).Hash -ne (Get-FileHash $built).Hash){throw 'Unexpected synthetic test copy'}
  if((Get-FileHash $originalBridge).Hash -ne $originalBridgeHash -or (Get-FileHash $fixtureBridge).Hash -eq $originalBridgeHash -or (Test-Path (Join-Path $stage 'owner-uat-fixture.mjs'))){throw 'Synthetic fixture must not modify or enter staged installer'}
  "Original installed bridge SHA $originalBridgeHash; isolated test-only bridge SHA $((Get-FileHash $fixtureBridge).Hash); exact installed executable SHA $((Get-FileHash (Join-Path $installed 'Vestra.exe')).Hash). Synthetic bridge imports local fs/readline only, no network; production installer unmodified."|Tee-Object -FilePath shots\whatsapp-owner-bundle.txt
  $root=Join-Path $base ('vestra-wa-owner-'+[guid]::NewGuid().ToString('N'));$env:VESTRA_WORKSPACE_ROOT=$root
  foreach($folder in @('Notes','Projects','Files','Exports','.vestra')){New-Item -ItemType Directory -Path (Join-Path $root $folder) -Force|Out-Null}
  $db=Join-Path $root '.vestra\workspace.db';python -c "import sqlite3,sys; sqlite3.connect(sys.argv[1]).close()" $db
  Start-Vestra '--autostart';Stop-Vestra
  $seedOwner=@'
import sqlite3,sys,json
c=sqlite3.connect(sys.argv[1]); assert c.execute('select max(version) from schema_migrations').fetchone()[0]>0
for k,v in [('native.onboarded','1'),('native.name','Synthetic Owner UAT'),('native.language','en'),('notch.hidden','false'),('native.morning-brief.config',json.dumps(dict(enabled=False,minute=0,catchup_end=1439,quiet_start=0,quiet_end=0,weekdays=False)))]: c.execute('insert into settings(key,value,updated_at) values(?,?,0) on conflict(key) do update set value=excluded.value',(k,v))
id=c.execute("INSERT INTO notes(title,folder,tags,body,updated_at) VALUES('Synthetic exact owner title','','','Original owner review body',1)").lastrowid
c.execute("INSERT INTO note_versions(note_id,title,folder,tags,body,created_at) VALUES(?,'Prior title','','','Prior owner history',1)",(id,));c.commit();print(id)
'@
  $noteId=python -c $seedOwner $db;if($LASTEXITCODE -ne 0 -or $noteId -notmatch '^\d+$'){throw 'Synthetic note fixture failed'}
  New-Item -ItemType File (Join-Path $root '.vestra\synthetic-owner-uat.ok')|Out-Null
  Start-Vestra 'settings';Open-WhatsAppSettings 'owner'
  $switch=$null;foreach($candidate in @(Find-Named 'WhatsApp Beta')){try{$null=$candidate.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern);$switch=$candidate;break}catch{}}
  Click-Element $switch
  $mode=@(Wait-Named 'Self-chat');if(!$mode.Count){throw 'Self-chat mode missing'};Click-Element $mode[0]
  $pair=@(Wait-Named 'Pair');if(!$pair.Count){throw 'Synthetic Pair action missing'}
  if((Get-FileHash $fixtureBridge).Hash -ne (Get-FileHash $fixture).Hash){throw 'Refuse Pair without exact offline fixture'}
  Click-Element $pair[0];if(!@(Wait-Named 'WhatsApp connected').Count){throw 'Synthetic linked session failed'}
  $signal=Join-Path $root '.vestra\synthetic-owner-incoming.json';$out=Join-Path $root '.vestra\synthetic-owner-outbound.jsonl'
  function Send-Owner([string]$id,[string]$body){$tmp=$signal+'.new';[IO.File]::WriteAllText($tmp,(@{id=$id;text=$body}|ConvertTo-Json -Compress));Move-Item $tmp $signal}
  function Owner-State {
    $read=@'
import sqlite3,sys,json
c=sqlite3.connect(sys.argv[1]); nid=int(sys.argv[2]); rec=c.execute("select 1 from sqlite_master where name='whatsapp_owner_note_receipts'").fetchone()
print(json.dumps(dict(body=c.execute('select body from notes where id=?',(nid,)).fetchone()[0],history=[r[0] for r in c.execute('select body from note_versions where note_id=? order by id',(nid,))],receipts=[list(r) for r in c.execute('select note,length(action),length(session),length(before_digest),length(after_digest) from whatsapp_owner_note_receipts')] if rec else [])))
'@
    $value=python -c $read $db $noteId;if($LASTEXITCODE -ne 0){throw 'Owner state check failed'};return ($value|ConvertFrom-Json)
  }
  Send-Owner 'owner-uat-1' "/note edit $noteId | Replacement owner review body"
  $review=@(Wait-NotchNamed 'Review owner request');if(!$review.Count){Shot 'whatsapp-owner-review-missing';throw 'Physical Notch review card missing'}
  if(@(Find-NotchNamed 'Accept').Count -ne 0){throw 'Collapsed review exposed Accept'}
  $state=Owner-State;if($state.body -ne 'Original owner review body' -or $state.receipts.Count -ne 0 -or $state.history.Count -ne 1){throw 'Mutation before desktop review'}
  $null=Snapshot-Notch 'whatsapp-owner-collapsed'
  Click-Element $review[0]
  $accept=@(Wait-NotchNamed 'Accept');if(!$accept.Count){Shot 'whatsapp-owner-accept-missing';throw 'Expanded physical Notch Accept missing'}
  Start-Sleep -Seconds 1
  $nodes=@(Snapshot-Notch 'whatsapp-owner-expanded-review');$visible=(@($nodes|Where-Object{-not $_.offscreen -and $_.rectangle -ne ''}|ForEach-Object{$_.name}) -join '|')
  foreach($text in @('Original owner review body','Replacement owner review body','Synthetic exact owner title','62000000001@s.whatsapp.net')){if(!$visible.Contains($text)){throw "Full exact local review missing: $text"}}
  $state=Owner-State;if($state.body -ne 'Original owner review body' -or $state.receipts.Count -ne 0){throw 'Review itself changed Note'}
  Click-Element $accept[0]
  $until=(Get-Date).AddSeconds(15);do{$state=Owner-State;if($state.body -eq 'Replacement owner review body'){break};Start-Sleep -Milliseconds 250}while((Get-Date)-lt $until)
  if($state.body -ne 'Replacement owner review body' -or $state.receipts.Count -ne 1 -or $state.history.Count -ne 2 -or $state.history[0] -ne 'Prior owner history' -or $state.history[1] -ne 'Original owner review body'){throw 'Exact Note/history/receipt not committed after physical Accept'}
  $state|ConvertTo-Json -Depth 5|Set-Content shots\whatsapp-owner-state-after-accept.json
  $null=Snapshot-Notch 'whatsapp-owner-accepted'
  if(!(Test-Path $out)){throw 'No scoped pending acknowledgement'}
  $outbound=@(Get-Content $out|ForEach-Object{$_|ConvertFrom-Json});if($outbound.Count -ne 1 -or $outbound[0].jid -ne '62000000001@s.whatsapp.net' -or $outbound[0].text -ne 'Menunggu Accept di desktop Windows'){throw 'Unexpected outbound or sensitive data disclosure'}
  Copy-Item $out shots\whatsapp-owner-outbound.jsonl
  # Replay on the same session must neither offer/commit again nor send a second ACK.
  Start-Sleep -Seconds 3;Send-Owner 'owner-uat-1' "/note edit $noteId | Replacement owner review body";Start-Sleep -Seconds 2
  $state=Owner-State;if($state.receipts.Count -ne 1 -or $state.history.Count -ne 2 -or @(Get-Content $out).Count -ne 1){throw 'Duplicate request replay'}
  $unlink=@(Wait-Named 'Unlink');if(!$unlink.Count){throw 'Synthetic Unlink action missing'};Click-Element $unlink[0]
  if(!@(Wait-Named 'Local keys removed; unlink on your phone too').Count){throw 'Synthetic local key cleanup not verified'}
  Stop-Vestra;Start-Vestra 'settings';$state=Owner-State;if($state.body -ne 'Replacement owner review body' -or $state.receipts.Count -ne 1 -or $state.history.Count -ne 2){throw 'Owner receipt/version changed on restart'}
  Open-WhatsAppSettings 'owner-restart'
  $mode=@(Wait-Named 'Self-chat');if(!$mode.Count){throw 'Synthetic restart mode missing'};Click-Element $mode[0]
  $pair=@(Wait-Named 'Pair');if(!$pair.Count -or (Get-FileHash $fixtureBridge).Hash -ne (Get-FileHash $fixture).Hash){throw 'Refuse restart Pair before fixture verified'};Click-Element $pair[0]
  if(!@(Wait-Named 'WhatsApp connected').Count){throw 'Synthetic restart session not connected'}
  Send-Owner 'owner-uat-1' "/note edit $noteId | Replacement owner review body";Start-Sleep -Seconds 3
  $state=Owner-State;if($state.receipts.Count -ne 1 -or $state.history.Count -ne 2 -or @(Get-Content $out).Count -ne 1 -or @(Find-NotchNamed 'Review owner request').Count -ne 0){throw 'Committed replay after restart was not silent/inert'}
  $unlink=@(Wait-Named 'Unlink');if(!$unlink.Count){throw 'Restart synthetic Unlink missing'};Click-Element $unlink[0];if(!@(Wait-Named 'Local keys removed; unlink on your phone too').Count){throw 'Restart synthetic local key cleanup unverified'}
  "Actual installed exact executable, separately substituted no-network fixture, physical Notch Review then Accept, full source/replacement visible before commit, one transaction receipt, prior history preserved, one scoped ACK, same-message replay and restart stable PASS"|Tee-Object -FilePath shots\whatsapp-owner-uat.txt
}finally{Stop-Vestra;$env:VESTRA_WORKSPACE_ROOT=$old}

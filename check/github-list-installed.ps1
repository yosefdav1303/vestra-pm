param([string]$Setup)
$ErrorActionPreference='Stop'
if(-not $env:GITHUB_ACTIONS){throw 'CI-only synthetic installed GitHub list smoke'}
$env:GH_TOKEN=$null
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms,System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class McpPointer {
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint x,uint y,uint d,UIntPtr e);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w,int cmd);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
 [StructLayout(LayoutKind.Sequential)] private struct Point {public int x,y;}
 [StructLayout(LayoutKind.Sequential)] private struct Rect {public int l,t,r,b;}
 private delegate bool Each(IntPtr w,IntPtr d);
 [DllImport("user32.dll")] private static extern bool EnumWindows(Each e,IntPtr d);
 [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr w);
 [DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr w,out Rect r);
 [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr w,out uint p);
 [DllImport("user32.dll")] private static extern IntPtr WindowFromPoint(Point p);
 public static uint PidAt(int x,int y){uint p;GetWindowThreadProcessId(WindowFromPoint(new Point{x=x,y=y}),out p);return p;}
 public static IntPtr Main(uint pid){
  IntPtr found=IntPtr.Zero; long area=0;
  EnumWindows((w,d)=>{uint p; GetWindowThreadProcessId(w,out p); Rect r;
   if(p==pid&&IsWindowVisible(w)&&GetWindowRect(w,out r)){int wide=r.r-r.l,tall=r.b-r.t;
    if(wide>350&&tall>250&&(long)wide*tall>area){area=(long)wide*tall;found=w;}}
   return true;},IntPtr.Zero);return found;
 }
}
"@
$base=Join-Path $env:RUNNER_TEMP ('vestra-gh-456-'+[guid]::NewGuid().ToString('N'))
$src=Join-Path $base 'original';$copy=Join-Path $base 'copied';$installed=Join-Path $base 'app'
$oldRoot=$env:VESTRA_WORKSPACE_ROOT;$oldLang=$env:VESTRA_LANG;$env:VESTRA_LANG='en'
$script:proc=$null;$script:db=$null
function Stop-App {
 if($script:proc -and -not $script:proc.HasExited){Stop-Process -Id $script:proc.Id;$script:proc.WaitForExit()}
 $script:proc=$null
 $exact=Join-Path $installed 'Vestra.exe'
 Get-Process Vestra -ErrorAction SilentlyContinue|Where-Object{$_.Path -eq $exact}|Stop-Process -Force
 Start-Sleep -Seconds 2
}
function Start-App([string]$root,[string]$page){
 $env:VESTRA_WORKSPACE_ROOT=$root;$script:db=Join-Path $root '.vestra\workspace.db'
 $script:proc=Start-Process (Join-Path $installed 'Vestra.exe') -ArgumentList $page -PassThru
 Start-Sleep -Seconds 10
 if($script:proc.HasExited){throw "Installed synthetic app exited: page=$page exit=$($script:proc.ExitCode)"}
}
function Window {
 $until=(Get-Date).AddSeconds(30)
 do {$w=[McpPointer]::Main([uint32]$script:proc.Id)
  if($w -ne [IntPtr]::Zero){return $w};Start-Sleep -Milliseconds 250
 }while((Get-Date) -lt $until)
 throw 'No exact installed main window'
}
function Nodes {
 $win=[System.Windows.Automation.AutomationElement]::FromHandle((Window))
 @($win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition))
}
function Visible($n){
 $r=$n.Current.BoundingRectangle;$bounds=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
 return (-not $n.Current.IsOffscreen -and $r.Width -gt 3 -and $r.Height -gt 3 -and $bounds.Contains([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2)))
}
function Take-Shot([string]$label){
 $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;$bitmap=[System.Drawing.Bitmap]::new($screen.Width,$screen.Height);$g=[System.Drawing.Graphics]::FromImage($bitmap)
 try{$g.CopyFromScreen($screen.Location,[System.Drawing.Point]::Empty,$screen.Size);$bitmap.Save((Join-Path $PWD "mcp-$label.png"))}finally{$g.Dispose();$bitmap.Dispose()}
 @(Nodes)|ForEach-Object{try{"$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.IsOffscreen) $($_.Current.BoundingRectangle)"}catch{}}|Set-Content "mcp-ui-$label.txt"
}
function Find-Visible([string]$id,[string]$name,[bool]$button=$false){
 $n=@(Nodes|Where-Object{(Visible $_) -and (-not $button -or $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button)})
 $exact=@($n|Where-Object{$id -and $_.Current.AutomationId -eq $id})
 if($exact.Count){return $exact}
 @($n|Where-Object{$name -and $_.Current.Name -eq $name})
}
function Press([string]$id,[string]$name,[string]$label){
 $until=(Get-Date).AddSeconds(15);$match=@()
 do{$match=@(Find-Visible $id $name $true);if($match.Count){break};Start-Sleep -Milliseconds 300}while((Get-Date) -lt $until)
 if(-not $match.Count){Take-Shot "$label-missing";throw "Visible button not found: $name"}
 # Prefer actual automation ID. If two Settings names exist, use the rightmost bot rail control.
 $node=$match[0]
 if($match.Count -gt 1 -and $name -eq 'Settings'){$node=@($match|Sort-Object{$_.Current.BoundingRectangle.X} -Descending)[0]}
 $r=$node.Current.BoundingRectangle
 $x=[int]($r.X+$r.Width/2);$y=[int]($r.Y+$r.Height/2)
 [McpPointer]::SetCursorPos($x,$y)|Out-Null;Start-Sleep -Milliseconds 300
 if([McpPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw "Target obscured: $name $r"}
 "Actual button target: $($node.Current.Name) $($node.Current.AutomationId) at $x/$y"
 [McpPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90
 [McpPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Seconds 1
 Take-Shot $label
}
function Open-Connectors([string]$label){
 $w=Window;[McpPointer]::ShowWindow($w,3)|Out-Null;[McpPointer]::SetForegroundWindow($w)|Out-Null;Start-Sleep -Seconds 2
 Press 'bot-settings' 'Settings' "$label-settings"
 if(-not @(Find-Visible '' 'Connectors').Count){throw 'Bot Settings connector pane did not open'}
}
function Read-OptIn {
 $value=python -c "import sqlite3,sys; r=sqlite3.connect(sys.argv[1]).execute('select value from settings where key=?',('native.connector.mcp.local.v1.0',)).fetchone();print(r[0] if r else 'missing')" $script:db
 if($LASTEXITCODE -ne 0){throw 'Workspace read failed'}
 return "$value"
}
function Reveal-Mcp([string]$name){
 if(@(Find-Visible '' $name $true).Count){return}
 $win=[System.Windows.Automation.AutomationElement]::FromHandle((Window))
 $r=$win.Current.BoundingRectangle
 $x=[int]($r.X+$r.Width*0.8);$y=[int]($r.Y+$r.Height*0.80)
 if([McpPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw 'Connector scroll target obscured'}
 [McpPointer]::SetCursorPos($x,$y)|Out-Null
 for($i=0;$i -lt 8;$i++){
  [McpPointer]::mouse_event(0x800,0,0,([uint32]4294967056),[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 250
  if(@(Find-Visible '' $name $true).Count){return}
 }
 throw "MCP UI not visible: $name"
}
function Mouse-Edit($node,[string]$value,[bool]$fixtureField=$false){
 $r=$node.Current.BoundingRectangle;$x=[int]($r.X+$r.Width/2);$y=[int]($r.Y+$r.Height/2)
 if([McpPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw 'Edit target obscured'}
 [McpPointer]::SetCursorPos($x,$y)|Out-Null;Start-Sleep -Milliseconds 200
 [McpPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 100;[McpPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 Start-Sleep -Milliseconds 350
 if($fixtureField){
   $focused=[System.Windows.Automation.AutomationElement]::FocusedElement
   if($focused.Current.ProcessId -ne [int]$script:proc.Id -or $focused.Current.ControlType -ne [System.Windows.Automation.ControlType]::Edit){throw 'Actual fixture Edit did not receive focus'}
   "Actual fixture edit focused at $x/$y, secure=$($focused.Current.IsPassword)"
 }
 [System.Windows.Forms.SendKeys]::SendWait('^a')
 if($fixtureField){[System.Windows.Forms.SendKeys]::SendWait($value)}
 else {Set-Clipboard -Value $value;[System.Windows.Forms.SendKeys]::SendWait('^v')}
 Start-Sleep -Milliseconds 700
 Set-Clipboard -Value 'Synthetic test'
}
function Find-FixtureEdit([string]$name,[int]$position){
 $nodes=@(Nodes|Where-Object{(Visible $_) -and $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Edit}|Sort-Object{$_.Current.BoundingRectangle.Y})
 $found=@($nodes|Where-Object{$_.Current.Name -eq $name})
 if($found.Count -eq 1){return $found[0]}
 if($nodes.Count -ne 2){throw 'Cannot identify two fixture fields'}
 return $nodes[$position]
}
function Fill-Fixture([string]$port,[string]$key){
 Reveal-Mcp 'Verify local fixture'
 # Scroll to the actual bottom of the connector list, leaving both fields and button in view.
 $w=[System.Windows.Automation.AutomationElement]::FromHandle((Window));$r=$w.Current.BoundingRectangle
 $x=[int]($r.X+$r.Width*0.8);$y=[int]($r.Y+$r.Height*0.75)
 if([McpPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw 'Connector scroll target obscured'}
 [McpPointer]::SetCursorPos($x,$y)|Out-Null
 for($i=0;$i -lt 4;$i++){[McpPointer]::mouse_event(0x800,0,0,([uint32]4294967056),[UIntPtr]::Zero);Start-Sleep -Milliseconds 250}
 $portNode=Find-FixtureEdit '127.0.0.1 port' 0
 Mouse-Edit $portNode $port $true
 $portAfter=Find-FixtureEdit '127.0.0.1 port' 0
 $vp=$null
 if($portAfter.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$vp)){
   if($vp.Current.Value -ne $port){throw 'Actual port input did not retain the exact synthetic port'}
   'Actual fixture port value verified through UIA'
 }
 $keyNode=Find-FixtureEdit 'Temporary fixture key' 1
 Mouse-Edit $keyNode $key $true
 Press 'connector-mcp-verify' 'Verify local fixture' 'verify-requested'
 $until=(Get-Date).AddSeconds(15)
 do {
   if(@(Find-Visible 'connector-mcp-verified' 'Verified local read fixture. /connector mcp search <query>').Count){Take-Shot 'verified';return}
   Start-Sleep -Milliseconds 400
 }while((Get-Date) -lt $until)
 "Synthetic fixture RPC count after real Verify: $(Count-Wire)"
 Take-Shot 'verify-failed';throw 'Real local fixture verification failed'
}
function Ask([string]$words,[string]$label){
 $all=@(Nodes|Where-Object{Visible $_})
 $edit=@($all|Where-Object{$_.Current.AutomationId -eq 'chat-input' -or $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Edit}|Sort-Object{$_.Current.BoundingRectangle.Y} -Descending)
 if($edit.Count){Mouse-Edit $edit[0] $words}
 else {
  $send=@($all|Where-Object{$_.Current.Name -eq 'Send'})
  if(-not $send.Count){throw 'Actual composer missing'}
  $r=$send[0].Current.BoundingRectangle;$x=[int]($r.X-180);$y=[int]($r.Y+$r.Height/2)
  if([McpPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw 'Composer target obscured'}
  [McpPointer]::SetCursorPos($x,$y)|Out-Null;Start-Sleep -Milliseconds 250
  [McpPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[McpPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  [System.Windows.Forms.SendKeys]::SendWait('^a');Set-Clipboard -Value $words;[System.Windows.Forms.SendKeys]::SendWait('^v');Start-Sleep -Milliseconds 800
 }
 [System.Windows.Forms.SendKeys]::SendWait('{ENTER}');Start-Sleep -Seconds 3
 Take-Shot $label
}
function Count-Wire {
 if(-not(Test-Path (Join-Path $base 'wire.txt'))){return 0}
 return @(Get-Content (Join-Path $base 'wire.txt')).Count
}
function Count-Model {
 if(-not(Test-Path (Join-Path $base 'model-wire.txt'))){return 0}
 return @(Get-Content (Join-Path $base 'model-wire.txt')).Count
}
function Wait-Model([int]$count){
 for($i=0;$i -lt 40;$i++){if((Count-Model) -eq $count){return};Start-Sleep -Milliseconds 250}
 throw "Exact model count expected $count observed $(Count-Model)"
}

$model=$null
try {
 New-Item -ItemType Directory -Path $base,$src,$installed -Force|Out-Null
 foreach($folder in @('Notes','Projects','Files','Exports','.vestra')){New-Item -ItemType Directory -Path (Join-Path $src $folder)|Out-Null}
 $srcDb=Join-Path $src '.vestra\workspace.db'
 $model=Start-Process python -ArgumentList @((Join-Path $PSScriptRoot 'github-list-model.py'),$base) -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $base 'model-out.txt') -RedirectStandardError (Join-Path $base 'model-error.txt')
 for($i=0;$i -lt 40 -and -not(Test-Path (Join-Path $base 'model-port.txt'));$i++){Start-Sleep -Milliseconds 250}
 $modelPort=Get-Content (Join-Path $base 'model-port.txt')
 $env:VESTRA_WORKSPACE_ROOT=$src
 $installer=Start-Process $Setup -ArgumentList "/S /D=$installed" -Wait -PassThru
 if($installer.ExitCode -ne 0){throw "Exact installer failed"}
 Start-Sleep -Seconds 3;Stop-App
 "SETUP SHA256 $((Get-FileHash $Setup).Hash) EXE SHA256 $((Get-FileHash (Join-Path $installed 'Vestra.exe')).Hash)"|Tee-Object -Append proof.txt
 Start-App $src 'settings';Stop-App
 $seed=@'
import sqlite3,sys,json
c=sqlite3.connect(sys.argv[1]); assert c.execute('select max(version) from schema_migrations').fetchone()[0]>0
for key,value in [('native.onboarded','1'),('native.name','Synthetic GitHub QA'),('native.language','en'),('notch.hidden','true'),('native.bot_intro','1'),('provider.kind','ollama'),('provider.name','Synthetic local model'),('provider.url','http://127.0.0.1:'+sys.argv[2]),('provider.model','synthetic-list'),('native.chats',json.dumps({'current':1,'chats':[{'id':1,'title':'Synthetic old private chat','turns':[[True,'PRIVATE_PRIOR_456'],[False,'Old private answer']], 'fold_private':True}],'folders':[],'archived':[]}))]:
    c.execute('insert into settings(key,value,updated_at) values(?,?,0) on conflict(key) do update set value=excluded.value',(key,value))
c.commit()
'@
 python -c $seed $srcDb $modelPort;if($LASTEXITCODE -ne 0){throw 'Fixture seed failed'}
 Start-App $src 'assistant';$w=Window;[McpPointer]::ShowWindow($w,3)|Out-Null;[McpPointer]::SetForegroundWindow($w)|Out-Null;Start-Sleep -Seconds 2
 Ask '/connector github prs 1 owner/repo open 1' 'no-grant-pr'
 Ask '/connector github issues 1 owner/repo closed 3' 'no-grant-issue'
 Ask '/connector github prs 1 owner/repo open 9' 'invalid-page'
 Ask '/connector github unknown ghu_SYNTHETIC_456_NOT_REAL' 'redacted'
 if((Count-Model) -ne 0){throw 'Unconfigured or malformed connector request reached model'}
 $assert=@'
import sqlite3,json,sys
c=sqlite3.connect(sys.argv[1]); raw=c.execute("select value from settings where key='native.chats'").fetchone()[0]
t=json.loads(raw)['chats'][0]['turns']
assert t[:2]==[[True,'PRIVATE_PRIOR_456'],[False,'Old private answer']]
assert t[2]==[True,'/connector github prs 1 owner/repo open 1'] and t[3][0] is False and 'GitHub App OAuth is not configured in this build.' in t[3][1]
assert t[4]==[True,'/connector github issues 1 owner/repo closed 3'] and t[5][0] is False and 'GitHub App OAuth is not configured in this build.' in t[5][1]
assert t[6]==[True,'/connector github prs 1 owner/repo open 9'] and t[7][0] is False and 'page 1-3' in t[7][1]
assert t[8]==[True,'/connector github [credential removed]'] and t[9][0] is False and 'GitHub credentials must not be entered in chat.' in t[9][1]
assert all('ghu_SYNTHETIC_456_NOT_REAL' not in row[0] for row in c.execute('select value from settings'))
assert len(t)==int(sys.argv[2])
'@
 python -c $assert $srcDb 10;if($LASTEXITCODE -ne 0){throw 'Exact no-grant/history/redaction DB check failed'}
 Ask 'Tell me one fact about birds' 'ordinary'
 Wait-Model 1
 python -c $assert $srcDb 12;if($LASTEXITCODE -ne 0){throw 'Ordinary current-turn model context or protected history failed'}
 Stop-App;Start-App $src 'assistant';Start-Sleep -Seconds 3
 python -c $assert $srcDb 12;if($LASTEXITCODE -ne 0){throw 'Restart history changed'}
 if((Count-Model) -ne 1){throw 'Restart replayed request'}
 Get-Content (Join-Path $base 'model-wire.txt')|Tee-Object mcp-model-wire.txt
 if((Get-Item (Join-Path $base 'model-error.txt')).Length -gt 0){throw 'Unexpected model error or private context'}
 'EXACT_INSTALLED_GITHUB_LIST_NO_GRANT_PASS typed PR/Issue list no grant, bounded page rejection, redaction, ordinary current request only, restart no replay'|Tee-Object -Append proof.txt
}finally{
 Stop-App
 if($model -and -not $model.HasExited){Stop-Process -Id $model.Id;$model.WaitForExit()}
 $env:VESTRA_WORKSPACE_ROOT=$oldRoot;$env:VESTRA_LANG=$oldLang
}

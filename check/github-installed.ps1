param([string]$Setup)
$ErrorActionPreference='Stop'
if(-not $env:GITHUB_ACTIONS){throw 'CI-only synthetic installed GitHub App OAuth smoke'}
$env:GH_TOKEN=$null
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms,System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class GithubPointer {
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
$base=Join-Path $env:RUNNER_TEMP ('vestra-github-440-'+[guid]::NewGuid().ToString('N'))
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
 do {$w=[GithubPointer]::Main([uint32]$script:proc.Id)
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
 try{$g.CopyFromScreen($screen.Location,[System.Drawing.Point]::Empty,$screen.Size);$bitmap.Save((Join-Path $PWD "github-$label.png"))}finally{$g.Dispose();$bitmap.Dispose()}
 @(Nodes)|ForEach-Object{try{"$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.IsOffscreen) $($_.Current.BoundingRectangle)"}catch{}}|Set-Content "github-ui-$label.txt"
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
 [GithubPointer]::SetCursorPos($x,$y)|Out-Null;Start-Sleep -Milliseconds 300
 if([GithubPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw "Target obscured: $name $r"}
 [GithubPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90
 [GithubPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Seconds 1
 Take-Shot $label
}
function Open-Connectors([string]$label){
 $w=Window;[GithubPointer]::ShowWindow($w,3)|Out-Null;[GithubPointer]::SetForegroundWindow($w)|Out-Null;Start-Sleep -Seconds 2
 Press 'bot-settings' 'Settings' "$label-settings"
 if(-not @(Find-Visible '' 'Connectors').Count){throw 'Bot Settings connector pane did not open'}
}
function Read-OptIn {
 $value=python -c "import sqlite3,sys; r=sqlite3.connect(sys.argv[1]).execute('select value from settings where key=?',('native.connector.oauth.github.app.optin.v1',)).fetchone();print(r[0] if r else 'missing')" $script:db
 if($LASTEXITCODE -ne 0){throw 'Workspace read failed'}
 return "$value"
}
function Scroll-Connector([bool]$down){
 $win=[System.Windows.Automation.AutomationElement]::FromHandle((Window));$r=$win.Current.BoundingRectangle
 $x=[int]($r.X+$r.Width*0.8);$y=[int]($r.Y+$r.Height*0.72)
 if([GithubPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw 'Connector wheel target obscured'}
 [GithubPointer]::SetCursorPos($x,$y)|Out-Null
 $delta=if($down){[uint32]4294967056}else{[uint32]240}
 [GithubPointer]::mouse_event(0x800,0,0,$delta,[UIntPtr]::Zero);Start-Sleep -Milliseconds 300
}
function Connector-Top {for($i=0;$i -lt 10;$i++){Scroll-Connector $false};Start-Sleep -Milliseconds 250}
function Assert-Off {
 if(-not @(Find-Visible 'connector-github-oauth-beta-enable' 'Enable GitHub OAuth' $true).Count){throw 'OAuth opt-in unavailable'}
 if(@(Find-Visible 'connector-github-oauth' 'GitHub App (device flow)').Count){throw 'GitHub OAuth unexpectedly visible when off'}
 $found=$false
 for($i=0;$i -lt 12;$i++){if(@(Find-Visible 'connector-row-github' 'GitHub').Count){$found=$true;break};Scroll-Connector $true}
 if(-not $found){Take-Shot 'legacy-row-missing';throw 'Explicit legacy row missing when beta off across actual Settings scroll'}
 Connector-Top
}
function Assert-On {
 if(-not @(Find-Visible 'connector-github-oauth-beta-disable' 'Disable GitHub OAuth' $true).Count){throw 'OAuth disable control missing'}
 if(-not @(Find-Visible 'connector-github-oauth' 'GitHub App (device flow)').Count){throw 'GitHub App device OAuth connection missing'}
 # Fresh test root must not have an account; do not press Connect or any sign-in control.
 $notConfigured=@(Find-Visible '' 'GitHub App OAuth is not configured in this build.')
 $notConnected=@(Find-Visible '' 'Not connected')
 if(-not $notConfigured.Count -and -not $notConnected.Count){throw 'Fresh OAuth connection incorrectly appears verified'}
}
function Ask-WithoutGrant {
 for($i=0;$i -lt 12;$i++){if(@(Find-Visible 'connector-row-github' 'GitHub').Count){throw 'Legacy manual row still visible with OAuth enabled'};Scroll-Connector $true}
 Connector-Top
 Press 'connector-back' 'Back to chat' 'return-chat'
 $all=@(Nodes|Where-Object{Visible $_})
 $edit=@($all|Where-Object{$_.Current.AutomationId -eq 'chat-input' -or $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Edit}|Sort-Object{$_.Current.BoundingRectangle.Y} -Descending)
 if($edit.Count){$r=$edit[0].Current.BoundingRectangle;$x=[int]($r.X+$r.Width/2);$y=[int]($r.Y+$r.Height/2)}
 else {
  $send=@($all|Where-Object{$_.Current.Name -eq 'Send'})
  if(-not $send.Count){throw 'Composer missing'}
  $r=$send[0].Current.BoundingRectangle;$x=[int]($r.X-180);$y=[int]($r.Y+$r.Height/2)
 }
 if([GithubPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw 'Composer target obscured'}
 [GithubPointer]::SetCursorPos($x,$y)|Out-Null;Start-Sleep -Milliseconds 250
 [GithubPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[GithubPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 $words='/connector github repo synthetic/fixture'
 Set-Clipboard -Value $words;[System.Windows.Forms.SendKeys]::SendWait('^v')
 Start-Sleep -Milliseconds 800
 [System.Windows.Forms.SendKeys]::SendWait('{ENTER}');Start-Sleep -Seconds 3
 Take-Shot 'search-without-grant'
 $verify=@'
import sqlite3,sys,json
c=sqlite3.connect(sys.argv[1]); row=c.execute("SELECT value FROM settings WHERE key='native.chats'").fetchone()
assert row,'chat missing'
turns=[(mine,words) for ch in json.loads(row[0]).get('chats',[]) for mine,words in ch.get('turns',[])]
assert (True,'/connector github repo synthetic/fixture') in turns,turns
assert any(not mine and ('Enable and verify GitHub App OAuth in Settings first.' in words or 'GitHub App OAuth is not configured in this build.' in words) for mine,words in turns),turns
assert all('From external connector: data' not in words for _,words in turns),turns
assert not any('access_token' in val or 'refresh_token' in val for (val,) in c.execute("select value from settings"))
print('Exact explicit search persisted a local connection-required reply, no connector result or credential fields.')
'@
 python -c $verify $script:db
 if($LASTEXITCODE -ne 0){throw 'Protected local no-grant search assertion failed'}
}
try {
 New-Item -ItemType Directory -Path $base,$src,$copy,$installed -Force|Out-Null
 foreach($candidate in @($src,$copy)){
  foreach($folder in @('Notes','Projects','Files','Exports','.vestra')){New-Item -ItemType Directory -Path (Join-Path $candidate $folder)|Out-Null}
 }
 $srcDb=Join-Path $src '.vestra\workspace.db';$copyDb=Join-Path $copy '.vestra\workspace.db'
 python -c "import sqlite3,sys; sqlite3.connect(sys.argv[1]).close()" $srcDb
 if($LASTEXITCODE -ne 0){throw 'Disposable database setup failed'}
 $env:VESTRA_WORKSPACE_ROOT=$src
 $setupHash=(Get-FileHash $Setup -Algorithm SHA256).Hash
 $installer=Start-Process $Setup -ArgumentList "/S /D=$installed" -Wait -PassThru
 if($installer.ExitCode -ne 0){throw 'Exact installer failed'}
 Start-Sleep -Seconds 3
 $appPath=Join-Path $installed 'Vestra.exe'
 Stop-App
 $appHash=(Get-FileHash (Join-Path $installed 'Vestra.exe') -Algorithm SHA256).Hash
 "setup SHA256 $setupHash; installed exe SHA256 $appHash"|Tee-Object github-hashes.txt
 Start-App $src 'settings';Stop-App
 $seed=@'
import sqlite3,sys
c=sqlite3.connect(sys.argv[1]); assert c.execute('select max(version) from schema_migrations').fetchone()[0]>0
for key,value in [('native.onboarded','1'),('native.name','Synthetic GitHub App OAuth QA'),('native.language','en'),('notch.hidden','true')]:
    c.execute('insert into settings(key,value,updated_at) values(?,?,0) on conflict(key) do update set value=excluded.value',(key,value))
c.commit()
'@
 python -c $seed $srcDb;if($LASTEXITCODE -ne 0){throw 'Synthetic migrated fixture seed failed'}
 Start-App $src 'assistant';Open-Connectors 'fresh';Assert-Off
 if((Read-OptIn) -notin @('missing','')){throw 'Fresh beta opt-in was persisted unexpectedly'}
 Press 'connector-github-oauth-beta-enable' 'Enable GitHub OAuth' 'enable-beta';Assert-On
 $marker=Read-OptIn;if($marker -notmatch '^[0-9a-f]{64}$'){throw 'Root-bound opt-in was not persisted'}
 Ask-WithoutGrant;Stop-App
 Start-App $src 'assistant';Open-Connectors 'restart-enabled';Assert-On
 if((Read-OptIn) -cne $marker){throw 'Opt-in changed across restart'}
 Stop-App
 python -c "import sqlite3,sys; a=sqlite3.connect(sys.argv[1]);b=sqlite3.connect(sys.argv[2]);a.backup(b);b.close();a.close()" $srcDb $copyDb
 if($LASTEXITCODE -ne 0){throw 'Synthetic database copy failed'}
 Start-App $copy 'assistant';Open-Connectors 'copied-workspace';Assert-Off
 if((Read-OptIn) -cne $marker){throw 'Copy unexpectedly altered original scoped marker'}
 Stop-App
 Start-App $src 'assistant';Open-Connectors 'original-reopened';Assert-On
 Press 'connector-github-oauth-beta-disable' 'Disable GitHub OAuth' 'disable-beta';Assert-Off
 if((Read-OptIn) -cne ''){throw 'Actual opt-out not persisted'}
 Stop-App;Start-App $src 'assistant';Open-Connectors 'restart-disabled';Assert-Off
 if((Read-OptIn) -cne ''){throw 'Opt-out changed across restart'}
 'EXACT_INSTALLED_GITHUB_APP_FOUNDATION_PASS default OFF, real Settings opt-in, no manual fallback, no provider signin/account, explicit local no-grant repo read, root persistence, copied-root refusal, real disable/restart'|Tee-Object github-uat.txt
}finally{Stop-App;$env:VESTRA_WORKSPACE_ROOT=$oldRoot;$env:VESTRA_LANG=$oldLang}

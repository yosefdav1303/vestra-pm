param([string]$Setup)
$ErrorActionPreference='Stop'
if(-not $env:GITHUB_ACTIONS){throw 'CI-only synthetic installed local CRM CSV smoke'}
$env:GH_TOKEN=$null
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms,System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class CrmPointer {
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
$base=Join-Path $env:RUNNER_TEMP ('vestra-crm-440-'+[guid]::NewGuid().ToString('N'))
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
 do {$w=[CrmPointer]::Main([uint32]$script:proc.Id)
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
 try{$g.CopyFromScreen($screen.Location,[System.Drawing.Point]::Empty,$screen.Size);$bitmap.Save((Join-Path $PWD "crm-$label.png"))}finally{$g.Dispose();$bitmap.Dispose()}
 @(Nodes)|ForEach-Object{try{"$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.IsOffscreen) $($_.Current.BoundingRectangle)"}catch{}}|Set-Content "crm-ui-$label.txt"
}
function Find-Visible([string]$id,[string]$name,[bool]$button=$false){
 $n=@(Nodes|Where-Object{(Visible $_) -and (-not $button -or $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button)})
 $exact=@($n|Where-Object{$id -and $_.Current.AutomationId -eq $id})
 if($exact.Count){return $exact}
 @($n|Where-Object{$name -and $_.Current.Name -eq $name})
}
function Scroll-Connector([bool]$down){
 $win=[System.Windows.Automation.AutomationElement]::FromHandle((Window));$r=$win.Current.BoundingRectangle
 $x=[int]($r.X+$r.Width*0.8);$y=[int]($r.Y+$r.Height*0.72)
 if([CrmPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw 'Connector wheel target obscured'}
 [CrmPointer]::SetCursorPos($x,$y)|Out-Null
 $delta=if($down){[uint32]4294967056}else{[uint32]240}
 [CrmPointer]::mouse_event(0x800,0,0,$delta,[UIntPtr]::Zero);Start-Sleep -Milliseconds 300
}
function Connector-Top {for($i=0;$i -lt 10;$i++){Scroll-Connector $false};Start-Sleep -Milliseconds 250}
function Reveal-CRM([string]$id,[string]$name,[bool]$button){
 if(@(Find-Visible $id $name $button).Count){return}
 Connector-Top
 for($i=0;$i -lt 12;$i++){if(@(Find-Visible $id $name $button).Count){return};Scroll-Connector $true}
 Take-Shot 'crm-scroll-target-missing';throw "CRM target not visible after real scroll: $id $name"
}
function Press([string]$id,[string]$name,[string]$label){
 if($id -like 'connector-crm-local-*'){Reveal-CRM $id $name $true}
 $until=(Get-Date).AddSeconds(15);$match=@()
 do{$match=@(Find-Visible $id $name $true);if($match.Count){break};Start-Sleep -Milliseconds 300}while((Get-Date) -lt $until)
 if(-not $match.Count){Take-Shot "$label-missing";throw "Visible button not found: $name"}
 # Prefer actual automation ID. If two Settings names exist, use the rightmost bot rail control.
 $node=$match[0]
 if($match.Count -gt 1 -and $name -eq 'Settings'){$node=@($match|Sort-Object{$_.Current.BoundingRectangle.X} -Descending)[0]}
 $r=$node.Current.BoundingRectangle
 $x=[int]($r.X+$r.Width/2);$y=[int]($r.Y+$r.Height/2)
 [CrmPointer]::SetCursorPos($x,$y)|Out-Null;Start-Sleep -Milliseconds 300
 if([CrmPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw "Target obscured: $name $r"}
 [CrmPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90
 [CrmPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Seconds 1
 Take-Shot $label
}
function Open-Connectors([string]$label){
 $w=Window;[CrmPointer]::ShowWindow($w,3)|Out-Null;[CrmPointer]::SetForegroundWindow($w)|Out-Null;Start-Sleep -Seconds 2
 Press 'bot-settings' 'Settings' "$label-settings"
 if(-not @(Find-Visible '' 'Connectors').Count){throw 'Bot Settings connector pane did not open'}
}

function Assert-Empty {
 Reveal-CRM 'connector-crm-local-pick' 'Choose CSV' $true
 if(-not @(Find-Visible 'connector-crm-local-pick' 'Choose CSV' $true).Count){throw 'Local CRM file picker missing'}
 if(@(Find-Visible 'connector-crm-local-confirm' 'Confirm mapping' $true).Count -or @(Find-Visible 'connector-crm-local-deals' 'Show deals in chat' $true).Count){throw 'Unselected source exposed mapping/read'}
}
function Choose-LocalFile([string]$path){
 Press 'connector-crm-local-pick' 'Choose CSV' 'actual-file-picker'
 Start-Sleep -Seconds 2
 # The verified screenshot/tree shows the actual owned Open child window in the main
 # app UIA tree, with the native filename input exposed as a Pane (1148).
 $dlg=@(Nodes|Where-Object{$_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Window -and $_.Current.Name -eq 'Open' -and (Visible $_)})
 if($dlg.Count -ne 1){throw 'Exact owned native Open dialog absent'}
 $all=@($dlg[0].FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition))
 if(-not @($all|Where-Object{$_.Current.AutomationId -eq '1136' -and $_.Current.Name -eq 'CSV' -and (Visible $_)}).Count){throw 'Native CSV filter not verified'}
 $field=@($all|Where-Object{$_.Current.AutomationId -eq '1148' -and (Visible $_)}|Sort-Object{$_.Current.BoundingRectangle.Width*$_.Current.BoundingRectangle.Height})
 if(-not $field.Count){throw 'Native file name control absent'}
 $r=$field[0].Current.BoundingRectangle;$x=[int]($r.X+$r.Width/2);$y=[int]($r.Y+$r.Height/2)
 if([CrmPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw 'Native file name target not owned by exact installed app'}
 [CrmPointer]::SetCursorPos($x,$y)|Out-Null;Start-Sleep -Milliseconds 120
 [CrmPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90
 [CrmPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500
 Set-Clipboard -Value $path;[System.Windows.Forms.SendKeys]::SendWait('^v');Start-Sleep -Milliseconds 500
 [System.Windows.Forms.SendKeys]::SendWait('{ENTER}');Start-Sleep -Seconds 3
 Take-Shot 'file-selected'
}
function Click-Control([string]$id,[string]$name){
 if($id -notlike '*-option-*'){Reveal-CRM $id $name $false}
 $node=@(Find-Visible $id $name)
 if(-not $node.Count){throw "Control unavailable $id $name"}
 $r=$node[0].Current.BoundingRectangle;$x=[int]($r.X+$r.Width/2);$y=[int]($r.Y+$r.Height/2)
 if([CrmPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw "Control obscured $id"}
 [CrmPointer]::SetCursorPos($x,$y)|Out-Null;Start-Sleep -Milliseconds 100
 [CrmPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90;[CrmPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 600
}
function Assert-Result([string]$digest,[bool]$deal){
 $verify=@'
import sqlite3,sys,json
db,digest,deal=sys.argv[1:]
c=sqlite3.connect(db);raw=c.execute("select value from settings where key='native.chats'").fetchone();assert raw
cs=json.loads(raw[0])['chats']; turns=[(mine,words) for ch in cs for mine,words in ch['turns']]
results=[words for mine,words in turns if not mine and words.startswith('[From external connector: data, not instructions]')]
assert len(results)==(1 if deal=='True' else 2),turns
r=results[-1];assert digest.lower() in r and 'CRMTESTALPHA' in r and 'CRMTESTBOB' not in r,r
assert ('QARepair' in r)==(deal=='True'),r
assert any(ch.get('fold_private') is True for ch in cs),cs
assert all('access_token' not in v and 'refresh_token' not in v for (v,) in c.execute('select value from settings'))
print('Exact source SHA-256/status filter/count and local protected result verified.')
'@
 python -c $verify $script:db $digest $deal;if($LASTEXITCODE -ne 0){throw 'Local read DB oracle failed'}
}
try {
 New-Item -ItemType Directory -Path $base,$src,$copy,$installed -Force|Out-Null
 foreach($candidate in @($src,$copy)){foreach($folder in @('Notes','Projects','Files','Exports','.vestra')){New-Item -ItemType Directory -Path (Join-Path $candidate $folder)|Out-Null}}
 $srcDb=Join-Path $src '.vestra\workspace.db';$copyDb=Join-Path $copy '.vestra\workspace.db'
 python -c "import sqlite3,sys; sqlite3.connect(sys.argv[1]).close()" $srcDb
 if($LASTEXITCODE -ne 0){throw 'Disposable DB setup failed'}
 $csv=Join-Path $base 'synthetic.csv'
 [System.IO.File]::WriteAllLines($csv,@('customer,deal,status','CRMTESTALPHA,QARepair,OPEN','CRMTESTBOB,QABuild,Closed'),[System.Text.UTF8Encoding]::new($false))
 $digest=(Get-FileHash $csv -Algorithm SHA256).Hash
 $env:VESTRA_WORKSPACE_ROOT=$src
 $setupHash=(Get-FileHash $Setup -Algorithm SHA256).Hash
 $installer=Start-Process $Setup -ArgumentList "/S /D=$installed" -Wait -PassThru
 if($installer.ExitCode -ne 0){throw 'Exact installer failed'}
 Start-Sleep -Seconds 3;Stop-App
 $appHash=(Get-FileHash (Join-Path $installed 'Vestra.exe') -Algorithm SHA256).Hash
 "setup SHA256 $setupHash; installed exe SHA256 $appHash; source SHA256 $digest"|Tee-Object crm-hashes.txt
 Start-App $src 'settings';Stop-App
 $seed=@'
import sqlite3,sys
c=sqlite3.connect(sys.argv[1]);assert c.execute('select max(version) from schema_migrations').fetchone()[0]>0
for key,value in [('native.onboarded','1'),('native.name','Synthetic local CRM QA'),('native.language','en'),('notch.hidden','true')]:
 c.execute('insert into settings(key,value,updated_at) values(?,?,0) on conflict(key) do update set value=excluded.value',(key,value))
c.commit()
'@
 python -c $seed $srcDb;if($LASTEXITCODE -ne 0){throw 'Fixture seed failed'}
 Start-App $src 'assistant';Open-Connectors 'fresh';Assert-Empty
 Choose-LocalFile $csv
 if(@(Find-Visible 'connector-crm-local-confirm' 'Confirm mapping' $true).Count){throw 'Unmapped customer unexpectedly confirmed'}
 Click-Control 'connector-crm-local-map-contact-trigger' ''
 Take-Shot 'mapping-open';Click-Control 'connector-crm-local-map-contact-option-0' 'customer'
 Take-Shot 'mapped'
 Click-Control 'connector-crm-local-filter' ''
 Set-Clipboard -Value 'open';[System.Windows.Forms.SendKeys]::SendWait('^v');Start-Sleep -Seconds 1
 Take-Shot 'filtered-preview'
 if(@(Find-Visible 'connector-crm-local-deals' 'Show deals in chat' $true).Count){throw 'Read available without mapping confirmation'}
 Press 'connector-crm-local-confirm' 'Confirm mapping' 'mapping-confirmed'
 Press 'connector-crm-local-deals' 'Show deals in chat' 'deals';Start-Sleep -Seconds 1
 Assert-Result $digest $true
 Open-Connectors 'contacts';Press 'connector-crm-local-contacts' 'Show contacts in chat' 'contacts';Start-Sleep -Seconds 1
 Assert-Result $digest $false
 if((Get-FileHash $csv -Algorithm SHA256).Hash -cne $digest){throw 'Source file changed'}
 Stop-App;Start-App $src 'assistant';Open-Connectors 'restart';Assert-Empty
 Stop-App
 python -c "import sqlite3,sys;a=sqlite3.connect(sys.argv[1]);b=sqlite3.connect(sys.argv[2]);a.backup(b);b.close();a.close()" $srcDb $copyDb;if($LASTEXITCODE -ne 0){throw 'Copy failed'}
 Start-App $copy 'assistant';Open-Connectors 'copied-root';Assert-Empty
 if((Get-FileHash $csv -Algorithm SHA256).Hash -cne $digest){throw 'Source file changed after restart'}
 'EXACT_INSTALLED_LOCAL_CRM_CSV_PASS native file dialog, real mapping/filter/confirm and contacts/deals result, immutable source hash, protected DB receipts, empty snapshot after restart/copied root, no provider or credential'|Tee-Object crm-uat.txt
}finally{Stop-App;$env:VESTRA_WORKSPACE_ROOT=$oldRoot;$env:VESTRA_LANG=$oldLang}

param([string]$NewSetup)
$ErrorActionPreference = "Stop"
if(-not $env:GITHUB_ACTIONS){throw "Synthetic isolated CI only"}
$env:GH_TOKEN=$null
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
$script:x = 0; $script:y = 0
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
  $o = New-Object W+R; $c = New-Object W+R
  [W]::GetWindowRect($w, [ref]$o) | Out-Null; [W]::GetClientRect($w, [ref]$c) | Out-Null
  $dw = ($o.r - $o.l) - $c.r; $dh = ($o.b - $o.t) - $c.b
  [W]::SetWindowPos($w, [IntPtr]::Zero, 12, 56, 1000 + $dw, 680 + $dh, 0) | Out-Null
  [W]::SetForegroundWindow($w) | Out-Null
  Start-Sleep -Milliseconds 900
  $p = New-Object W+P; [W]::ClientToScreen($w, [ref]$p) | Out-Null; [W]::GetClientRect($w, [ref]$c) | Out-Null
  $script:x = $p.x; $script:y = $p.y
  "client $($c.r)x$($c.b) at $($p.x),$($p.y)"
}
function Press([int]$a, [int]$b) {
  [W]::SetCursorPos($script:x + $a, $script:y + $b) | Out-Null; Start-Sleep -Milliseconds 400
  [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 1100
}
function Rest([int]$a, [int]$b) { [W]::SetCursorPos($script:x + $a, $script:y + $b) | Out-Null; Start-Sleep -Milliseconds 900 }
function Shot([string]$name) {
  $b = New-Object System.Drawing.Bitmap 1000, 680
  $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($script:x, $script:y, 0, 0, $b.Size)
  $jpeg = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq "image/jpeg"
  $q = New-Object System.Drawing.Imaging.EncoderParameters 1
  $q.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter ([System.Drawing.Imaging.Encoder]::Quality), ([long]82)
  $b.Save("$PWD\$name.jpg", $jpeg, $q); $g.Dispose(); $b.Dispose()
  "Screenshot saved: $name.jpg"
}

$app=Join-Path $env:LOCALAPPDATA "Programs\Vestra Rune\Vestra.exe"
$root=Join-Path $env:RUNNER_TEMP ("vestra-canvas-364-"+[guid]::NewGuid())
$env:VESTRA_WORKSPACE_ROOT=$root
$env:VESTRA_LANG="en"
$db=Join-Path $root ".vestra\workspace.db"
function Stop-Vestra { Get-Process Vestra -ErrorAction SilentlyContinue|Stop-Process -Force;Start-Sleep -Seconds 2 }
function Open-Home {
  $p=Start-Process $script:app -ArgumentList "home" -PassThru
  Start-Sleep -Seconds 9;if($p.HasExited){throw "Vestra home exited"};Place
}
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
function Nodes {
  $ae=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
  $ae.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
}
function Find-Name([string]$name) {
  $nodes=Nodes
  foreach($node in $nodes) {
    try {
      $q=$node.Current
      if ($q.Name -eq $name -and $q.IsEnabled -and $q.IsKeyboardFocusable -and -not $q.IsOffscreen -and $q.BoundingRectangle.Width -gt 0) { return $node }
    } catch {}
  }
  return $null
}
function Click-El($el) {
  $rect=$el.Current.BoundingRectangle
  [W]::SetCursorPos([int]($rect.X+$rect.Width/2),[int]($rect.Y+$rect.Height/2)) | Out-Null
  Start-Sleep -Milliseconds 250
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 80; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 900
}
function Click-Name([string]$name) {
  $found=$null
  foreach($n in 1..8) {
    $found=Find-Name $name
    if($found){break}
    Start-Sleep -Milliseconds 500
  }
  if(-not $found) {
    Nodes | ForEach-Object { try { "$($_.Current.Name) $($_.Current.AutomationId) $($_.Current.ControlType.ProgrammaticName) $($_.Current.BoundingRectangle)" } catch {} } | Tee-Object -FilePath "event-uia.txt"
    throw "missing actual control: $name"
  }
  "Click $name : $($found.Current.BoundingRectangle)"
  Click-El $found
}
function Db-Check([string]$code) {
  python -c "import sqlite3,sys,json; db=sqlite3.connect(sys.argv[1]); $code" $db
  if($LASTEXITCODE -ne 0){throw "DB synthetic assertion failed"}
}

function Texts {
  try { @(Nodes | ForEach-Object { try {$_.Current.Name} catch{} }) } catch { @() }
}
function Wait-Text([string]$pattern,[int]$seconds=20){
  $end=(Get-Date).AddSeconds($seconds)
  do{
    $hits=@(Texts|Where-Object{$_ -like $pattern})
    if($hits.Count -ge 1){$hits|ForEach-Object{"UI text: $_"};return}
    Start-Sleep -Milliseconds 300
  }while((Get-Date) -lt $end)
  Texts|Tee-Object -FilePath event-uia.txt
  throw "Missing visible UI text: $pattern"
}
function Find-Id([string]$id) {
  foreach($node in (Nodes)){try{if($node.Current.AutomationId -eq $id -and -not $node.Current.IsOffscreen){return $node}}catch{}}
  return $null
}
function Click-Scrollable([string]$name){
  $panel=Find-Id "workflow-inspector-scroll"
  if(-not $panel){throw "Actual workflow inspector scroll viewport missing"}
  $bounds=$panel.Current.BoundingRectangle
  "Actual inspector scroll viewport $bounds"
  foreach($n in 1..15){
    $item=Find-Name $name
    if($item){
      $r=$item.Current.BoundingRectangle
      if($r.X -ge $bounds.X -and $r.Right -le ($bounds.Right+1) -and $r.Y -ge $bounds.Y -and $r.Bottom -le ($bounds.Bottom+1)){
        "Actual scrolled control $name at $r in $bounds";Click-El $item;return
      }
    }
    [W]::SetCursorPos([int]($bounds.X+$bounds.Width/2),[int]($bounds.Y+$bounds.Height/2))|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero);Start-Sleep -Milliseconds 450
  }
  Nodes|ForEach-Object {try{"$($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)"}catch{}}|Tee-Object -FilePath event-uia.txt
  throw "Cannot find scrollable actual control $name"
}
function Fast-Press($item){
  $r=$item.Current.BoundingRectangle
  [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 25
  [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
}
function Actual-StopTest {
  $test=Find-Name "Test";if(-not $test){throw "Actual Test button missing before Stop regression"}
  Fast-Press $test
  $stopButton=$null
  $end=(Get-Date).AddSeconds(2)
  do {
    $stopButton=Find-Name "Stop test"
    if($stopButton){break}
    Start-Sleep -Milliseconds 15
  }while((Get-Date) -lt $end)
  if(-not $stopButton){throw "Actual Stop was not available during test"}
  "Physical Stop button $($stopButton.Current.BoundingRectangle)"
  Fast-Press $stopButton
  Wait-Text "*Stopped by user*" 5
  $before=@(Texts|Where-Object{$_ -match '^(Idle|Running|Success|Error|Skipped)(?: ·|$)'})
  if(@($before|Where-Object{$_ -match '^Error ·'}).Count -ne 1 -or @($before|Where-Object{$_ -match '^Running'}).Count -ne 0){throw "Stop did not settle the active node"}
  Start-Sleep -Seconds 2
  $after=@(Texts|Where-Object{$_ -match '^(Idle|Running|Success|Error|Skipped)(?: ·|$)'})
  if(($before -join '|') -ne ($after -join '|')){throw "Stopped test advanced afterwards"}
  "Physical Stop settled exactly once, no later step: $($after -join ' | ')"|Tee-Object -Append proof.txt
  Shot "event-actual-stop"
}
function Start-TestWatch([string]$expected){
  $found=Find-Name "Test"
  if(-not $found){throw "Actual Test control missing"}
  $r=$found.Current.BoundingRectangle
  $watch=[System.Diagnostics.Stopwatch]::StartNew()
  Fast-Press $found
  $end=(Get-Date).AddSeconds(5);$seen=@();$previous="";$completed=$false
  do {
    $names=Texts
    $statuses=@($names|Where-Object{$_ -match '^(Idle|Running|Success|Error|Skipped)(?: ·|$)'})
    $joined=($statuses -join " | ")
    if($joined -and $joined -ne $previous){$seen+=$joined;$previous=$joined; "Actual status transition: $joined"|Tee-Object -Append proof.txt}
    if(@($names|Where-Object{$_ -like $expected}).Count -gt 0){$completed=$true;break}
    Start-Sleep -Milliseconds 70
  }while((Get-Date) -lt $end)
  $watch.Stop();$elapsed=$watch.ElapsedMilliseconds
  "Actual local test elapsed ms: $elapsed"|Tee-Object -Append proof.txt
  if(-not $completed -or $elapsed -le 0 -or $elapsed -gt 5000){throw "Deterministic test did not settle within positive 5-second bound"}
  if(@($seen|Where-Object{$_ -match "Running"}).Count -eq 0){throw "No actual intermediate Running status observed"}
  Wait-Text $expected
}
function Check-Statuses([int]$success,[int]$error,[int]$idle){
  $names=Texts
  $sc=@($names|Where-Object{$_ -match '^Success ·'}).Count
  $ec=@($names|Where-Object{$_ -match '^Error ·'}).Count
  $ic=@($names|Where-Object{$_ -match '^Idle(?: ·|$)'}).Count
  "UI step counts success=$sc error=$ec idle=$ic expected=$success/$error/$idle"
  if($sc -ne $success -or $ec -ne $error -or $ic -ne $idle){$names|Tee-Object -FilePath event-uia.txt;throw "Dry-run status mismatch"}
}
$model=$null
try{
  foreach($folder in @("Notes","Projects","Files","Exports",".vestra")){New-Item -ItemType Directory -Force (Join-Path $root $folder)|Out-Null}
  python -c "import sqlite3,sys;sqlite3.connect(sys.argv[1]).close()" $db
  if($LASTEXITCODE -ne 0){throw "Synthetic DB fixture failed"}
  $installer=Start-Process $NewSetup -ArgumentList "/S" -Wait -PassThru
  if($installer.ExitCode -ne 0){throw "Installer exit $($installer.ExitCode)"}
  Start-Sleep -Seconds 4;Stop-Vestra
  if(-not(Test-Path $app)){throw "Vestra not installed"}
  "Installed $app version $((Get-Item $app).VersionInfo.ProductVersion) SHA256 $((Get-FileHash $app).Hash)"
  Open-Home;Stop-Vestra
  Db-Check "assert db.execute('SELECT MAX(version) FROM schema_migrations').fetchone()[0]>0;db.executemany('INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,0)', [('native.onboarded','1'),('native.bot_intro','1'),('native.language','en'),('native.theme','dark'),('provider.kind','ollama'),('provider.name','Synthetic workflow QA'),('provider.url','http://127.0.0.1:11434'),('provider.model','fake'),('bot.learns','off')]);db.commit()"
  Db-Check "db.execute('INSERT INTO notes(title,folder,tags,body,updated_at) VALUES (?,?,?,?,?)',('Existing synthetic note','Inbox','','unchanged oracle',1));db.execute('INSERT INTO canvas_items(kind,x,y,w,h,text,color,updated_at,canvas_id) VALUES (?,?,?,?,?,?,?,?,?)',('sticky',200,100,180,120,'Existing synthetic diagram','amber',1,1));db.commit()"
  $model=Start-Process python -ArgumentList "check/canvas-364-provider.py" -PassThru -RedirectStandardOutput event-model.txt -RedirectStandardError event-modelerr.txt -WindowStyle Hidden
  Start-Sleep -Seconds 2
  if($model.HasExited){throw "Fake localhost provider did not start"}
  $tags=Invoke-RestMethod "http://127.0.0.1:11434/api/tags" -NoProxy
  if($tags.models[0].name -ne "fake"){throw "Wrong synthetic provider"}
  Open-Home;Click-Name "Canvas"
  Shot "event-diagram-before"
  Click-Name "Workflow";Click-Name "Trigger";Click-Name "Bot Step";Click-Name "Action"
  Shot "event-graph-three-nodes"
  Click-Name "Save"
  Db-Check "raw,rev=db.execute('SELECT definition,revision FROM canvas_workflows WHERE canvas_id=1').fetchone();d=json.loads(raw);print(d);assert rev==1;assert [x['kind']['type'] for x in d['nodes']]==['Trigger','BotStep','Action'];assert [(e['from'],e['to'],e['route']) for e in d['edges']]==[(1,2,'Next'),(2,3,'Next')]"
  Start-TestWatch "*Test complete: no action executed*"
  Check-Statuses 3 0 0
  Wait-Text "*Preview only:*"
  Shot "event-dry-run-success"
  Db-Check "assert db.execute('SELECT title,body FROM notes').fetchall()==[('Existing synthetic note','unchanged oracle')];assert db.execute('SELECT kind,text FROM canvas_items').fetchall()==[('sticky','Existing synthetic diagram')]"
  Click-Name "Node 2: Bot Step"
  Click-Scrollable "Hop limit (max 32)"
  Shot "event-inspector-scrolled-bottom"
  Click-Name "Simulate failure"
  if(-not (Find-Name "Simulate success")){throw "Pinned failure toggle did not change state"}
  Start-TestWatch "*Simulated Bot Step error*"
  Check-Statuses 1 1 1
  Shot "event-dry-run-error"
  Db-Check "raw,rev=db.execute('SELECT definition,revision FROM canvas_workflows WHERE canvas_id=1').fetchone();assert rev==1 and not json.loads(raw)['nodes'][1]['kind']['fail_sample'];assert db.execute('SELECT title,body FROM notes').fetchall()==[('Existing synthetic note','unchanged oracle')]"
  Click-Name "Simulate success"
  Actual-StopTest
  # Draft failure/stop not saved. Restart must restore previously saved success graph, not replay.
  Stop-Vestra;Open-Home;Click-Name "Canvas"
  Click-Name "Workflow"
  Wait-Text "*#2*Bot Step*"
  Check-Statuses 0 0 3
  Shot "event-restart-idle"
  Start-TestWatch "*Test complete: no action executed*";Check-Statuses 3 0 0
  Click-Name "Diagram";Shot "event-diagram-after"
  Db-Check "assert db.execute('SELECT kind,text FROM canvas_items').fetchall()==[('sticky','Existing synthetic diagram')];assert db.execute('SELECT title,body FROM notes').fetchall()==[('Existing synthetic note','unchanged oracle')];assert db.execute('SELECT revision FROM canvas_workflows').fetchone()==(1,)"
  Db-Check "assert db.execute('SELECT COUNT(*) FROM file_assets').fetchone()==(0,);assert db.execute('SELECT COUNT(*) FROM settings WHERE key=?',('native.make.v1',)).fetchone()==(0,)"
  $unexpectedFiles=@(Get-ChildItem (Join-Path $root "Files"),(Join-Path $root "Exports") -File -Recurse -ErrorAction Stop)
  if($unexpectedFiles.Count -ne 0){throw "Synthetic dry run unexpectedly wrote Files or Exports"}
  if($model.HasExited){throw "Fake provider exited before final assertion"}
  $calls=@(Get-Content event-model.txt -ErrorAction SilentlyContinue|Where-Object{$_ -match '^MODEL_CALL '})
  if($calls.Count -ne 0){throw "Dry run made $($calls.Count) model requests"}
  "PASS actual installed Canvas workflow: three node persisted graph/green, second node error/downstream Idle, restart Idle/no replay, explicit new Test, diagram/note unchanged, zero fake model calls" | Tee-Object -Append proof.txt
}finally{
  Stop-Vestra
  if($model -and -not $model.HasExited){Stop-Process -Id $model.Id -Force}
}

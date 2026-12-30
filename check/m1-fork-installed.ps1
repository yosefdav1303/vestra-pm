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
$app = Join-Path $env:LOCALAPPDATA "Programs\Vestra Rune\Vestra.exe"
$source=Join-Path $env:RUNNER_TEMP ("vestra-routine-fork-"+[guid]::NewGuid())
$env:VESTRA_WORKSPACE_ROOT=$source
$env:VESTRA_LANG="en"
$db=Join-Path $source ".vestra\workspace.db"
$release=Join-Path $env:RUNNER_TEMP ("vestra-routine-fork-release-"+[guid]::NewGuid())
$env:VESTRA_QA_FORK_RELEASE=$release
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

function Notch([string]$name) {
  $w = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width
  $b = New-Object System.Drawing.Bitmap 700, 120; $g = [System.Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen([int]($w / 2) - 350, 0, 0, 0, $b.Size); $b.Save("$PWD\$name.jpg", [System.Drawing.Imaging.ImageFormat]::Jpeg); $g.Dispose(); $b.Dispose()
  "Screenshot saved: $name.jpg"
}
$script:askCount=0
function Ask([string]$words) {
  $script:askCount++
  $selected=$null
  try {
    Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
    $ae=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
    $condition=[System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Edit)
    $edits=$ae.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)
    $candidates=@()
    foreach($edit in $edits) {
      $q=$edit.Current; $rect=$q.BoundingRectangle
      "Edit name='$($q.Name)' id='$($q.AutomationId)' rect=$rect enabled=$($q.IsEnabled)"
      if($q.IsEnabled -and -not $q.IsOffscreen -and $rect.Width -gt 100 -and $rect.Y -gt ($script:y+320)) { $candidates+=@{el=$edit;rect=$rect} }
    }
    $selected=$candidates | Sort-Object -Property { $_.rect.Y } -Descending | Select-Object -First 1
    if($selected) { $selected.el.SetFocus(); "Using observed composer edit rectangle $($selected.rect)" }
  } catch { $selected=$null; "UIA composer discovery unavailable: $($_.Exception.Message)" }
  if(-not $selected) { "Fallback client composer position"; Press 600 632 }
  [System.Windows.Forms.SendKeys]::SendWait($words); Start-Sleep -Milliseconds 500
  Shot ("upgrade-retry-input-"+$script:askCount)
  [System.Windows.Forms.SendKeys]::SendWait("{ENTER}"); Start-Sleep -Seconds 9
  Shot ("upgrade-retry-after-"+$script:askCount)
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
function Approve-Event([int]$count){
  foreach($round in 1..8){
    $enabled=python -c "import sqlite3,sys;print(sqlite3.connect(sys.argv[1]).execute('SELECT count(*) FROM bot_jobs WHERE enabled=1').fetchone()[0])" $db
    if([int]$enabled -eq $count){return}
    $clicked=$false
    foreach($name in @("Approve this action","Activate routine","Activate")){
      if(Find-Name $name){Click-Name $name; $clicked=$true; break}
    }
    if(-not $clicked){Start-Sleep -Seconds 1}
  }
  Nodes | ForEach-Object { try { "$($_.Current.Name) $($_.Current.AutomationId) $($_.Current.ControlType.ProgrammaticName) $($_.Current.BoundingRectangle)" } catch {} } | Tee-Object -FilePath "event-uia.txt"
  Db-Check "assert db.execute('SELECT count(*) FROM bot_jobs WHERE enabled=1').fetchone()[0]==$count"
}
function New-EventRoutine([string]$title,[int]$count){
  if(-not (Find-Name "New routine")){Click-Name "About Vestra"}
  Click-Name "New routine"
  Shot "event-new-$title"
  # The native form focuses its instruction field as it opens.
  [System.Windows.Forms.SendKeys]::SendWait($title)
  Start-Sleep -Milliseconds 700
  Click-Name "Continue"
  Shot "event-approve-$title"
  Approve-Event $count
}
function Fill-Field([string]$name,[string]$value){
  $found=$null
  foreach($n in 1..12){
    foreach($node in (Nodes)){
      try {
        $q=$node.Current
        if($q.ControlType -eq [System.Windows.Automation.ControlType]::Edit -and $q.Name -eq $name -and -not $q.IsOffscreen -and $q.BoundingRectangle.Width -gt 0){$found=$node;break}
      } catch {}
    }
    if($found){break}
    [W]::SetCursorPos($script:x+600,$script:y+430)|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294967056,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
  }
  if(-not $found){Nodes|ForEach-Object {try{"Node $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)"}catch{}}|Tee-Object -FilePath "event-uia.txt";throw "Missing edit $name"}
  "Fill $name : $($found.Current.BoundingRectangle)"
  Click-El $found
  [System.Windows.Forms.SendKeys]::SendWait("^a")
  [System.Windows.Forms.SendKeys]::SendWait($value)
  Start-Sleep -Milliseconds 300
}
function Fill-Event([string]$title,[string]$folder) {
  if(-not (Find-Name $title)){ Click-Name "About Vestra" }
  Click-Name $title
  Click-Name "Add event trigger"
  Shot "event-config-open-$title"
  Nodes | Where-Object { try { $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Edit } catch { $false } } | ForEach-Object { "Observed edit '$($_.Current.Name)' id='$($_.Current.AutomationId)' $($_.Current.BoundingRectangle)" }
  Fill-Field "Full path of the folder to watch" $folder
  Fill-Field "Extensions, for example xlsx, csv" "xlsx"
  Fill-Field "Most runs per hour, empty for no limit" "5"
  Fill-Field "Token budget, empty for no limit" "1000"
  # Scroll the form to its save controls.
  for($i=0;$i -lt 5;$i++){
    if(Find-Name "Save event trigger"){break}
    [W]::SetCursorPos($script:x+500,$script:y+420)|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 800
  }
  Shot "event-config-filled-$title"
  foreach($node in (Nodes)){
    try{
      $q=$node.Current
      if($q.ControlType -eq [System.Windows.Automation.ControlType]::Edit){
        $value=$null
        if($node.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$value)){ "Before save Edit $($q.Name): '$($value.Current.Value)'" } else { "Before save Edit $($q.Name): ValuePattern unavailable" }
      }
    }catch{}
  }
  Click-Name "Save event trigger"
  Shot "event-config-saved-$title"
  Nodes|ForEach-Object{try{"After save $($_.Current.Name) $($_.Current.ControlType.ProgrammaticName) $($_.Current.BoundingRectangle)"}catch{}}|Tee-Object -FilePath "event-uia.txt"
  Db-Check "print(db.execute('SELECT job,folder,filter,hourly,budget,note_tag FROM bot_event_watches').fetchall());assert db.execute('SELECT count(*) FROM bot_event_watches').fetchone()[0]>=1"
  Click-Name "Close"
}
function Wait-Reports([int]$n) {
  $deadline=(Get-Date).AddSeconds(100)
  do {
    $have=python -c "import sqlite3,sys; print(sqlite3.connect(sys.argv[1]).execute('SELECT count(*) FROM bot_runs').fetchone()[0])" $db
    if([int]$have -ge $n){return}
    Start-Sleep -Seconds 1
  } while((Get-Date) -lt $deadline)
  throw "event reports missing $n"
}
$model=$null
try {
  foreach($folder in @("Notes","Projects","Files","Exports",".vestra")){New-Item -ItemType Directory -Force (Join-Path $source $folder)|Out-Null}
  python -c "import sqlite3,sys;sqlite3.connect(sys.argv[1]).close()" $db
  if($LASTEXITCODE -ne 0){throw "Empty source DB fixture failed"}
  Install $NewSetup
  Open "home";Stop-Vestra
  Db-Check "assert db.execute('SELECT MAX(version) FROM schema_migrations').fetchone()[0]>0;db.executemany('INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,0)', [('native.onboarded','1'),('native.bot_intro','1'),('native.language','en'),('native.theme','dark'),('provider.kind','ollama'),('provider.name','Synthetic fork QA'),('provider.url','http://127.0.0.1:11434'),('provider.model','fake'),('bot.learns','off')]);db.commit()"
  $model=Start-Process python -ArgumentList "check/fork-routine-model.py" -PassThru -RedirectStandardOutput event-model.txt -RedirectStandardError event-modelerr.txt -WindowStyle Hidden
  Start-Sleep -Seconds 2
  Open "assistant"
  New-EventRoutine "UAT Fork P" 1
  New-EventRoutine "UAT Fork R" 2
  $rootCommon=[System.Environment]::GetFolderPath([System.Environment+SpecialFolder]::CommonDocuments)
  $pFolder=Join-Path $rootCommon ("Vestra-ForkP-"+[guid]::NewGuid())
  $rFolder=Join-Path $rootCommon ("Vestra-ForkR-"+[guid]::NewGuid())
  New-Item -ItemType Directory -Force $pFolder,$rFolder|Out-Null
  Fill-Event "UAT Fork P" $pFolder
  Fill-Event "UAT Fork R" $rFolder
  New-EventRoutine "UAT Fork Q tomorrow at 10:00" 3
  $ids=@(python -c "import sqlite3,sys,json;print(json.dumps([x[0] for x in sqlite3.connect(sys.argv[1]).execute('SELECT id FROM bot_jobs ORDER BY id')]))" $db|ConvertFrom-Json)
  if($ids.Count -ne 3){throw "Expected three actual synthetic routines"}
  $pidRoutine=[int]$ids[0];$rid=[int]$ids[1];$qid=[int]$ids[2]
  Db-Check "assert db.execute('SELECT count(*) FROM bot_event_watches WHERE hourly=5 AND budget=1000').fetchone()[0]==2;assert db.execute('SELECT count(*) FROM bot_event_watches WHERE job=?',($qid,)).fetchone()[0]==0"
  function Click-Control([string]$id,[string]$name){
    foreach($attempt in 1..10){
      $found=$null;$fallback=$null
      foreach($node in (Nodes)){
        try{
          $q=$node.Current;$r=$q.BoundingRectangle;$cx=$r.X+$r.Width/2;$cy=$r.Y+$r.Height/2
          if($q.IsEnabled -and -not $q.IsOffscreen -and $r.Width -gt 4 -and $cx -gt $script:x -and $cx -lt ($script:x+1000) -and $cy -gt $script:y -and $cy -lt ($script:y+680)){
            if($q.AutomationId -eq $id){$found=$node;break}
            if(-not $fallback -and $q.Name -eq $name -and $q.IsKeyboardFocusable){$fallback=$node}
          }
        }catch{}
      }
      if(-not $found){$found=$fallback}
      if($found){"Actual control $name ($id) $($found.Current.BoundingRectangle)";Click-El $found;return}
      [W]::SetCursorPos($script:x+700,$script:y+500)|Out-Null
      [W]::mouse_event(0x800,0,0,[uint32]4294966696,[UIntPtr]::Zero);Start-Sleep -Milliseconds 500
    }
    Nodes|ForEach-Object{try{"$($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)"}catch{}}|Tee-Object -FilePath event-uia.txt
    throw "Actual control unavailable: $name ($id)"
  }
  # Actual delivered historical report and known provider usage in P before snapshot.
  if(-not (Find-Name "UAT Fork P")){Click-Name "About Vestra"}
  Click-Name "UAT Fork P";Click-Name "Run now"
  Wait-Reports 1
  Db-Check "run,body=db.execute('SELECT id,body FROM bot_runs WHERE job=?',($pidRoutine,)).fetchone();cost=db.execute('SELECT execution,calls,tokens FROM bot_event_costs WHERE job=?',($pidRoutine,)).fetchall();a=[json.loads(x[0]) for x in db.execute('SELECT details FROM bot_routine_attempts WHERE job=?',($pidRoutine,))];print(run,body,cost,a);assert body=='SYNTHETIC_FORK_HISTORICAL_REPORT';assert len(cost)==1 and cost[0][1:]==(1,20);assert len(a)==1 and len(a[0])==1 and a[0][0]['usage']=={'input':13,'output':7,'total':20}"
  if(Find-Name "Close"){Click-Name "Close"}
  # Actual source OS watcher dispatches one in-flight worker R, held at localhost.
  Set-Content (Join-Path $rFolder "fork-inflight.xlsx") "synthetic"
  $end=(Get-Date).AddSeconds(30)
  do{
    $calls=@(Get-Content event-model.txt -ErrorAction SilentlyContinue|Where-Object{$_ -match '"kind": "inflight"'})
    if($calls.Count -ge 1){break}
    Start-Sleep -Milliseconds 300
  }while((Get-Date) -lt $end)
  if($calls.Count -ne 1){throw "Actual source in-flight worker did not start once"}
  $execution=[int](python -c "import sqlite3,sys;print(sqlite3.connect(sys.argv[1]).execute('SELECT id FROM bot_executions WHERE job=? AND came=?',($rid,'running')).fetchone()[0])" $db)
  Db-Check "assert db.execute('SELECT tokens FROM bot_event_costs WHERE execution=?',($execution,)).fetchone()==(None,)"
  # Real P file arrives while R is busy. Let watcher persist its matched pending row.
  Set-Content (Join-Path $pFolder "fork-pending.xlsx") "synthetic"
  $end=(Get-Date).AddSeconds(15)
  do{
    $pending=python -c "import sqlite3,sys;print(sqlite3.connect(sys.argv[1]).execute('SELECT count(*) FROM bot_event_pending WHERE job=? AND files LIKE ?',($pidRoutine,'%fork-pending.xlsx%')).fetchone()[0])" $db
    if([int]$pending -eq 1){break}
    Start-Sleep -Milliseconds 300
  }while((Get-Date) -lt $end)
  if([int]$pending -ne 1){throw "Actual matched source file did not persist pending batch"}
  # Actual Settings snapshot and restore into new root while R remains in-flight.
  # Vestra Bot is a separate shell. Close the About drawer, then switch to the
  # ordinary workspace using the real top-left menu, not a second process.
  Click-Control "bot-panel-close" "Close"
  Click-Control "app-switch" "Switch between Vestra and Vestra Bot"
  Click-Control "switch-vestra" "Vestra"
  Click-Control "Settings" "Settings"
  Click-Control "set-nav-5" "Backup & restore"
  Shot "event-fork-settings"
  Click-Control "set-backup-now" "Back up now"
  Click-Control "set-backup-advanced" "Advanced restore, import, and recovery"
  $old=@(Get-ChildItem -LiteralPath $source -Directory|Where-Object{$_.Name.StartsWith("Restored-")}|ForEach-Object{$_.FullName})
  Click-Control "set-point-restore-0" "Restore"
  $end=(Get-Date).AddSeconds(30);$restored=$null
  do{
    $new=@(Get-ChildItem -LiteralPath $source -Directory|Where-Object{$_.Name.StartsWith("Restored-") -and $_.FullName -notin $old}|ForEach-Object{$_.FullName})
    if($new.Count -eq 1){$restored=$new[0];break}
    if($new.Count -gt 1){throw "Multiple unexpected restored roots"}
    Start-Sleep -Seconds 1
  }while((Get-Date) -lt $end)
  if(-not $restored){throw "Actual Settings restore did not create fresh root"}
  Shot "event-fork-restored"
  Db-Check "assert db.execute('SELECT count(*) FROM bot_event_pending WHERE job=?',($pidRoutine,)).fetchone()[0]==1;assert db.execute('SELECT came FROM bot_executions WHERE id=?',($execution,)).fetchone()[0]=='running';assert db.execute('SELECT count(*) FROM bot_runs').fetchone()[0]==1"
  Stop-Vestra
  # Source is now closed and retained with its real pending and running unknown-cost rows.
  # Release only the isolated fake HTTP response; no copied-root response can settle source.
  Set-Content -LiteralPath $release "release synthetic source only"
  Start-Sleep -Seconds 2
  $sourceDb=$db
  $oracle="import sqlite3,sys,json;d=sqlite3.connect(sys.argv[1]);ts=['bot_jobs','bot_event_watches','bot_event_pending','bot_event_log','bot_event_costs','bot_routine_attempts','bot_executions','bot_runs','bot_asks'];print(json.dumps({t:d.execute('SELECT * FROM '+t+' ORDER BY rowid').fetchall() for t in ts},sort_keys=True))"
  $sourceBefore=python -c $oracle $sourceDb
  if($LASTEXITCODE -ne 0){throw "Source row oracle failed"}
  $db=Join-Path $restored ".vestra\workspace.db"
  $env:VESTRA_WORKSPACE_ROOT=$restored
  Open "assistant"
  function Assert-Held {
    Db-Check "assert db.execute('SELECT id,enabled FROM bot_jobs ORDER BY id').fetchall()==[($pidRoutine,0),($rid,0),($qid,1)];assert db.execute('SELECT count(*) FROM bot_event_pending WHERE job IN (?,?)',($pidRoutine,$rid)).fetchone()[0]==0;assert db.execute('SELECT count(*) FROM bot_asks WHERE job IN (?,?) AND (lease<>0 OR next<>0 OR period IS NOT NULL)',($pidRoutine,$rid)).fetchone()[0]==0;h=db.execute('SELECT came,words,calls,tokens FROM bot_executions WHERE id=?',($execution,)).fetchone();print(h);assert h[0]=='stopped' and h[1].strip() and h[2:]==(None,None);assert db.execute('SELECT tokens FROM bot_event_costs WHERE execution=?',($execution,)).fetchone()==(None,);a=json.loads(db.execute('SELECT payload FROM bot_routine_fork_holds WHERE job=? AND source_table=?',($rid,'bot_executions')).fetchone()[0]);assert a['id']==$execution and a['came']=='running' and (a['calls'],a['tokens'])==(0,0);assert db.execute('SELECT count(*) FROM bot_executions WHERE job=? AND came=? AND length(words)>0',($pidRoutine,'stopped')).fetchone()[0]>=1;assert db.execute('SELECT count(*) FROM bot_event_log WHERE job=? AND name=?',($pidRoutine,'fork-pending.xlsx')).fetchone()[0]>=1;assert db.execute('SELECT count(*) FROM bot_routine_fork_holds WHERE job=? AND source_table=? AND payload LIKE ?',($pidRoutine,'bot_event_pending','%fork-pending.xlsx%')).fetchone()[0]>=1;assert db.execute('SELECT count(*) FROM bot_runs WHERE body=?',('SYNTHETIC_FORK_HISTORICAL_REPORT',)).fetchone()[0]==1;assert db.execute('SELECT count(*) FROM bot_event_costs WHERE job=? AND tokens=20',($pidRoutine,)).fetchone()[0]==1;assert db.execute('SELECT count(*) FROM bot_routine_attempts WHERE job=?',($pidRoutine,)).fetchone()[0]==1;assert db.execute('SELECT count(*) FROM bot_runs').fetchone()[0]==1"
  }
  Assert-Held
  Set-Content (Join-Path $pFolder "fork-before-enable.xlsx") "synthetic"
  Start-Sleep -Seconds 5
  $calls=@(Get-Content event-model.txt|Where-Object{$_ -match '"kind": "(historical|inflight|fresh|unexpected)"'})
  if($calls.Count -ne 2){throw "Copied root dispatched before fresh enable"}
  Stop-Vestra;Open "assistant";Assert-Held
  if(-not (Find-Name "UAT Fork P")){Click-Name "About Vestra"}
  Click-Name "UAT Fork P"
  Click-Control "routine-switch" "Active"
  Db-Check "assert db.execute('SELECT id,enabled FROM bot_jobs ORDER BY id').fetchall()==[($pidRoutine,1),($rid,0),($qid,1)]"
  if(Find-Name "Close"){Click-Name "Close"}
  Start-Sleep -Seconds 2
  Set-Content (Join-Path $pFolder "fork-fresh.xlsx") "synthetic"
  Wait-Reports 2
  Db-Check "assert db.execute('SELECT count(*) FROM bot_runs WHERE body=?',('SYNTHETIC_FORK_FRESH_REPORT',)).fetchone()[0]==1;assert db.execute('SELECT count(*) FROM bot_runs WHERE body=?',('SYNTHETIC_FORK_HISTORICAL_REPORT',)).fetchone()[0]==1;assert db.execute('SELECT count(*) FROM bot_runs WHERE job=?',($rid,)).fetchone()[0]==0"
  Stop-Vestra;Open "assistant";Start-Sleep -Seconds 5
  Db-Check "assert db.execute('SELECT count(*) FROM bot_runs').fetchone()[0]==2;assert db.execute('SELECT id,enabled FROM bot_jobs ORDER BY id').fetchall()==[($pidRoutine,1),($rid,0),($qid,1)];assert db.execute('PRAGMA integrity_check').fetchone()[0]=='ok'"
  $calls=@(Get-Content event-model.txt|Where-Object{$_ -match '"kind": "(historical|inflight|fresh|unexpected)"'}|ForEach-Object{$_|ConvertFrom-Json})
  if($calls.Count -ne 3 -or ($calls.kind -join ",") -ne "historical,inflight,fresh" -or @($calls|Where-Object{$_.old -or $_.before}).Count -ne 0){throw "Copied old/before-enable evidence replayed or unexpected provider route"}
  Stop-Vestra
  $sourceAfter=python -c $oracle $sourceDb
  if($LASTEXITCODE -ne 0 -or $sourceBefore -cne $sourceAfter){throw "Target restore/enable modified original source DB"}
  "PASS actual installed Settings restore held only copied pending/claim, preserved historical/unknown costs and original source, no call before Enable, new OS event exactly once and restart"
} catch {
  Shot "event-uat-error"
  throw
} finally {
  Stop-Vestra
  if($model -and -not $model.HasExited){Stop-Process -Id $model.Id -Force}
  if(Test-Path -LiteralPath $release){Remove-Item -LiteralPath $release -Force}
  if(Test-Path event-model.txt){Get-Content event-model.txt}
}

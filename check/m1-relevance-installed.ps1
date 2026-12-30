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
$db = Join-Path $env:APPDATA "com.vestra.productivity\workspace\.vestra\workspace.db"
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
    Nodes | ForEach-Object { try { "$($_.Current.Name) $($_.Current.AutomationId) $($_.Current.ControlType.ProgrammaticName) $($_.Current.BoundingRectangle)" } catch {} } | Out-File "event-uia.txt"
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
  Fill-Field "Most runs per hour, empty for no limit" "1"
  Fill-Field "Token budget, empty for no limit" "100"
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
  Install $NewSetup
  Open "home"; Stop-Vestra
  Db-Check "db.executemany('INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,0)', [('native.onboarded','1'),('native.bot_intro','1'),('native.language','en'),('native.theme','dark'),('provider.kind','ollama'),('provider.name','Synthetic'),('provider.url','http://127.0.0.1:11434'),('provider.model','fake')]); db.commit()"
  $model=Start-Process python -ArgumentList "check/event-uat-model.py" -PassThru -RedirectStandardOutput event-model.txt -RedirectStandardError event-modelerr.txt -WindowStyle Hidden
  Start-Sleep -Seconds 2
  Open "assistant"
  New-EventRoutine "UAT Relevance Check" 1
  Db-Check "assert db.execute('SELECT count(*) FROM bot_jobs').fetchone()[0]==1"
  $folder=Join-Path ([System.Environment]::GetFolderPath([System.Environment+SpecialFolder]::CommonDocuments)) "Vestra-SyntheticG19Watch"
  $made=New-Item -ItemType Directory -Force $folder
  if(-not (Test-Path -LiteralPath $folder -PathType Container)){throw "Synthetic fixture directory is not visible"}
  "Fixture folder: $($made.FullName) Test-Path=True owner=$((Get-Acl -LiteralPath $folder).Owner)"
  Fill-Event "UAT Relevance Check" $folder
  Stop-Vestra
  # Simulate previously approved cloud models now disconnected. The installed UI intentionally
  # cannot select a disconnected model. Bind exact actual local event source; no cloud credentials.
  Db-Check "job,bot,c=db.execute('SELECT id,bot,config FROM bot_jobs').fetchone(); jc=json.loads(c); f,flt,h,b=db.execute('SELECT folder,filter,hourly,budget FROM bot_event_watches WHERE job=?',(job,)).fetchone();watch={'job':job,'folder':f,'filter':json.loads(flt),'hourly':h,'budget':b};bind=json.dumps([bot,jc.get('project'),jc['output'],watch],separators=(',',':'),ensure_ascii=False); primary={'provider':'chatgpt','via':'key','model':'gpt-6.2-sol','base':None};checker={'provider':'claude','via':'key','model':'claude-haiku-5-5','base':None}; model={'primary':primary,'fallback':None};check={'model':checker,'criterion':'Only urgent delivery reports','scope':'files','binding':bind};db.execute('INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,0)',('routine.model.'+str(job),json.dumps(model)));db.execute('INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,0)',('routine.check.'+str(job),json.dumps(check)));db.commit()"
  Open "assistant"
  if(-not (Find-Name "UAT Relevance Check")){Click-Name "About Vestra"}
  Click-Name "UAT Relevance Check"
  for($i=0;$i -lt 8;$i++){
    if(Find-Name "Edit relevance check"){break}
    [W]::SetCursorPos($script:x+500,$script:y+420)|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
  }
  Click-Name "Edit relevance check"
  Shot "event-g19-editor"
  if(Find-Name "Delete"){throw "Delete action must not be visible during checker configuration"}
  $names=@(Nodes|ForEach-Object{try{$_.Current.Name}catch{}})
  if(-not @($names|Where-Object{$_ -match "matching filenames, not folder paths or file contents"}).Count){throw "Missing checker evidence disclosure"}
  $current=$null
  foreach($node in (Nodes)){
    try{ if($node.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button -and $node.Current.Name -match "haiku"){ $current=$node;break } }catch{}
  }
  if(-not $current){throw "Saved checker model button not visible"}
  Click-El $current
  Shot "event-g19-checker-picker"
  $names=@(Nodes|ForEach-Object{try{$_.Current.Name}catch{}})
  if(-not ($names -contains "No connected economy model is available.")){throw "Disconnected account appeared as available economy choice"}
  Click-Name "Cancel"
  Db-Check "cfg=json.loads(db.execute('SELECT value FROM settings WHERE key LIKE ?',('routine.check.%',)).fetchone()[0]);assert cfg['criterion']=='Only urgent delivery reports' and cfg['model']['model']=='claude-haiku-5-5'"
  Click-Name "Close"
  Set-Content (Join-Path $folder "no-match.txt") "synthetic"
  Start-Sleep -Seconds 5
  Db-Check "assert db.execute('SELECT count(*) FROM bot_runs').fetchone()[0]==0"
  Set-Content (Join-Path $folder "batch-one.xlsx") "synthetic"
  Wait-Reports 1
  Db-Check "print(db.execute('SELECT came,calls,tokens,words FROM bot_executions').fetchall());assert db.execute('SELECT count(*) FROM bot_executions WHERE came=? AND calls=0 AND words LIKE ?',('deferred','%relevance checker is disconnected%')).fetchone()[0]==1;a=json.loads(db.execute('SELECT details FROM bot_routine_attempts').fetchone()[0]);print(a);assert len(a)==1 and a[0]['to']['model']=='claude-haiku-5-5' and a[0]['called']==False and a[0]['usage']['total']==None"
  Db-Check "assert db.execute('SELECT count(*) FROM bot_runs WHERE card=1 AND mark=1 AND status=?',('pending',)).fetchone()[0]==1"
  Shot "event-g19-deferred"
  [W]::SetCursorPos([int]([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width/2),1)|Out-Null
  Start-Sleep -Seconds 3
  Shot "event-g19-deferred-notch"
  Stop-Vestra
  Open "assistant"
  Start-Sleep -Seconds 8
  Db-Check "assert db.execute('SELECT count(*) FROM bot_runs').fetchone()[0]==1;assert db.execute('PRAGMA integrity_check').fetchone()[0]=='ok'"
  $calls=@(Get-Content event-model.txt|Where-Object{$_ -match '^\{'}|ForEach-Object{$_|ConvertFrom-Json}|Where-Object{$_.one -or $_.two -or $_.cap})
  if($calls.Count -ne 0){throw "Disconnected checker silently invoked chat model"}
  "PASS actual installed G19 editor evidence disclosure, economy choices unavailable, Cancel preserves saved condition, disconnected checker defers with no execution or replay"
} catch {
  Shot "event-uat-error"
  throw
} finally {
  Stop-Vestra
  if($model -and -not $model.HasExited){Stop-Process -Id $model.Id -Force}
  if(Test-Path event-model.txt){Get-Content event-model.txt}
}

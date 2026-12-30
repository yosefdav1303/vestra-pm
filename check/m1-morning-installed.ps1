# Synthetic Windows executable UAT: this never runs on a user's workspace.
param([string]$NewSetup, [string]$Out = "shots")
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This synthetic smoke is restricted to GitHub Actions' }
$env:GH_TOKEN=$null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
$installer=Start-Process $NewSetup -ArgumentList '/S' -Wait -PassThru
if($installer.ExitCode -ne 0){throw "Exact installer exit $($installer.ExitCode)"}
Start-Sleep -Seconds 3
Get-Process Vestra -ErrorAction SilentlyContinue|Stop-Process -Force
$Exe=Join-Path $env:LOCALAPPDATA 'Programs\Vestra Rune\Vestra.exe'
if(-not (Test-Path $Exe)){throw 'Exact installed executable unavailable'}
"Installed executable $Exe SHA256 $((Get-FileHash $Exe).Hash)"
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
  public static IntPtr Notch() {
    var found=IntPtr.Zero;
    EnumWindows((w,d)=>{ R r; if(IsWindowVisible(w)&&Ours(w)&&GetWindowRect(w,out r)&&r.t<=45&&r.b-r.t>20&&r.b-r.t<380&&r.r-r.l>80){found=w;return false;}return true;},IntPtr.Zero);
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
$root = Join-Path $env:RUNNER_TEMP ("vestra-brief-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
$oldRoot = $env:VESTRA_WORKSPACE_ROOT
$env:VESTRA_WORKSPACE_ROOT = $root
$process = $null
$model=$null
function Start-Vestra {
  # Installed package uses the actual ordinary home entry to initialize/open the root;
  # the Notch scheduler still runs while this native main window is open.
  $script:process = Start-Process $Exe -ArgumentList "home" -PassThru
  Start-Sleep -Seconds 15
  $live=@(Get-Process Vestra -ErrorAction SilentlyContinue)
  if ($live.Count -eq 0) { throw 'Synthetic installed Vestra process exited unexpectedly' }
  "Actual installed process IDs: $($live.Id -join ',')"
}
function Stop-Vestra {
  Get-Process Vestra -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Seconds 2
  $script:process = $null
}
function Screenshot([string]$name) {
  $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bitmap = [System.Drawing.Bitmap]::new($screen.Width, $screen.Height)
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  try {
    $graphics.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
    $bitmap.Save((Join-Path $Out "$name.png"))
  } finally { $graphics.Dispose(); $bitmap.Dispose() }
}
try {
  New-Item -ItemType Directory -Force -Path $Out | Out-Null
  # Custom workspace roots deliberately reject nonexistent databases. Make
  # an empty, disposable database and layout; the actual executable creates
  # the schema via its production migration path before we seed fixtures.
  foreach ($folder in @('Notes', 'Projects', 'Files', 'Exports', '.vestra')) {
    New-Item -ItemType Directory -Path (Join-Path $root $folder) | Out-Null
  }
  $db = Join-Path $root ".vestra\workspace.db"
  python -c "import sqlite3, sys; sqlite3.connect(sys.argv[1]).close()" $db
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path $db)) { throw 'Synthetic empty database creation failed' }
  Start-Vestra
  Stop-Vestra
  $seed = @'
import sqlite3, sys, json, time
db = sqlite3.connect(sys.argv[1])
schema = db.execute('SELECT MAX(version) FROM schema_migrations').fetchone()[0]
assert schema and schema > 0, 'actual executable did not migrate this isolated workspace'
print('Isolated workspace migrated by actual Vestra executable, schema',schema)
now = int(time.time())
cfg = dict(enabled=True, minute=0, weekdays=False, quiet_start=0, quiet_end=0, catchup_end=1439)
for key, value in [('native.onboarded','1'), ('notch.hidden','false'), ('native.morning-brief.config',json.dumps(cfg)),('native.language','en'),('provider.kind','ollama'),('provider.name','Synthetic local zero-call QA'),('provider.url','http://127.0.0.1:11434'),('provider.model','fake')]:
    db.execute('INSERT INTO settings(key,value,updated_at) VALUES (?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value',(key,value,now))
db.execute("DELETE FROM settings WHERE key='native.morning-brief.state'")
db.execute("INSERT INTO notes(title,folder,tags,body,updated_at) VALUES (?,?,?,?,?)",('Synthetic brief fixture','Inbox','','- [ ] Check invoice\n- [ ] Review report\n- [ ] Call supplier\n- [x] Completed fixture',now))
db.execute("INSERT INTO tasks(title,due_date,created_at,updated_at) VALUES (?,?,?,?)",('SYNTHETIC_TASK_NOT_IN_BRIEF',now,now,now))
db.commit()
'@
  python -c $seed $db
  if ($LASTEXITCODE -ne 0) { throw 'Synthetic brief seed failed' }
  $model=Start-Process python -ArgumentList 'check/event-uat-model.py' -PassThru -RedirectStandardOutput event-model.txt -RedirectStandardError event-modelerr.txt -WindowStyle Hidden
  Start-Sleep -Seconds 2
  Start-Vestra
  Screenshot 'morning-brief-local'
  $verify = @'
import sqlite3, sys, json, datetime
db = sqlite3.connect(sys.argv[1])
row = db.execute("SELECT value FROM settings WHERE key='native.morning-brief.state'").fetchone()
assert row, 'executable did not produce a Morning Brief marker'
state = json.loads(row[0])
assert state['day'] == datetime.date.today().isoformat(), state['day']
assert state['saved_note'] is None and not state['dismissed'], state
assert len(state['items']) == 3, state['items']
assert all('Checklist' in i['source'] for i in state['items'])
assert {i['words'] for i in state['items']} == {'Check invoice','Review report','Call supplier'}
notes = db.execute("SELECT body FROM notes WHERE title='Synthetic brief fixture'").fetchall()
assert notes == [('- [ ] Check invoice\n- [ ] Review report\n- [ ] Call supplier\n- [x] Completed fixture',)]
assert db.execute("SELECT COUNT(*) FROM notes WHERE tags='vestra-morning-brief'").fetchone()[0] == 0
print(row[0])
'@
  $first = python -c $verify $db
  if ($LASTEXITCODE -ne 0) { throw 'Initial executable brief verification failed' }
  Stop-Vestra
  Start-Vestra
  Screenshot 'morning-brief-after-restart'
  $second = python -c $verify $db
  if ($LASTEXITCODE -ne 0 -or $first -cne $second) { throw 'Morning Brief replay or source change after executable restart' }
  # Exercise actual Notch acceptance, not a direct DB mutation. Local brief alert
  # is the only alert in this disposable workspace.
  function Notch-Node([string]$name){
    $w=[W]::Notch()
    if($w -eq [IntPtr]::Zero){return $null}
    $root=[System.Windows.Automation.AutomationElement]::FromHandle($w)
    foreach($node in $root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)){
      try{if($node.Current.Name -eq $name -and $node.Current.IsEnabled -and -not $node.Current.IsOffscreen -and $node.Current.BoundingRectangle.Width -gt 0){return $node}}catch{}
    }
    return $null
  }
  function Notch-Click([string]$name){
    $found=$null
    foreach($n in 1..10){
      $found=Notch-Node $name
      if($found){break}
      [W]::SetCursorPos([int]([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width/2),1)|Out-Null
      Start-Sleep -Milliseconds 600
    }
    if(-not $found){[W]::All();throw "Actual Notch control unavailable: $name"}
    $r=$found.Current.BoundingRectangle
    "Notch actual $name $r"
    [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null
    Start-Sleep -Milliseconds 250
    [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 800
  }
  function Assert-NoSaved {
    python -c "import sqlite3,sys,json;db=sqlite3.connect(sys.argv[1]);s=json.loads(db.execute('SELECT value FROM settings WHERE key=?',('native.morning-brief.state',)).fetchone()[0]);assert s['saved_note'] is None and db.execute('SELECT count(*) FROM notes WHERE tags=?',('vestra-morning-brief',)).fetchone()[0]==0" $db
    if($LASTEXITCODE -ne 0){throw 'Daily Note mutated before explicit Accept'}
  }
  [W]::SetCursorPos([int]([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width/2),1)|Out-Null
  Start-Sleep -Seconds 2
  Notch-Click 'Open'
  Screenshot 'morning-brief-open'
  Notch-Click 'Save as Daily Note'
  Assert-NoSaved
  Notch-Click 'Reject'
  Assert-NoSaved
  Notch-Click 'Save as Daily Note'
  Assert-NoSaved
  Notch-Click 'Accept'
  Screenshot 'morning-brief-accepted'
  $savedVerify=@'
import sqlite3,sys,json,datetime
db=sqlite3.connect(sys.argv[1])
state=json.loads(db.execute("SELECT value FROM settings WHERE key='native.morning-brief.state'").fetchone()[0])
assert state['day']==datetime.date.today().isoformat()
assert state['saved_note'] is not None
notes=db.execute("SELECT id,body FROM notes WHERE tags='vestra-morning-brief'").fetchall()
assert len(notes)==1 and notes[0][0]==state['saved_note']
assert all(x in notes[0][1] for x in ('Check invoice','Review report','Call supplier'))
assert 'SYNTHETIC_TASK_NOT_IN_BRIEF' not in notes[0][1]
source=db.execute("SELECT body FROM notes WHERE title='Synthetic brief fixture'").fetchone()[0]
assert source=='- [ ] Check invoice\n- [ ] Review report\n- [ ] Call supplier\n- [x] Completed fixture'
assert db.execute('PRAGMA integrity_check').fetchone()[0]=='ok'
print(json.dumps([state['saved_note'],notes[0][1]],ensure_ascii=False))
'@
  $saved=python -c $savedVerify $db
  if($LASTEXITCODE -ne 0){throw 'Accepted Daily Note verification failed'}
  Stop-Vestra
  Start-Vestra
  $again=python -c $savedVerify $db
  if($LASTEXITCODE -ne 0 -or $saved -cne $again){throw 'Accepted Daily Note duplicated or changed after restart'}
  $calls=@(Get-Content event-model.txt -ErrorAction SilentlyContinue|Where-Object{$_ -match '^\{'})
  if($calls.Count -ne 0){throw 'Local-only Morning Brief unexpectedly used AI'}
  "Installed Windows: local source-only brief, exact one-shot restart, actual Notch Reject/Accept Daily Note, zero AI calls PASS" |
    Tee-Object -FilePath (Join-Path $Out 'morning-brief-uat.txt')
} finally {
  Stop-Vestra
  if($model -and -not $model.HasExited){Stop-Process -Id $model.Id -Force}
  if(Test-Path event-model.txt){Get-Content event-model.txt}
  $env:VESTRA_WORKSPACE_ROOT = $oldRoot
}

# Synthetic Windows executable UAT: this never runs on a user's workspace.
param([string]$Exe = "native\target\release\vestra-native.exe", [string]$Out = "shots")
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This synthetic smoke is restricted to GitHub Actions' }
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$root = Join-Path $env:RUNNER_TEMP ("vestra-brief-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
$oldRoot = $env:VESTRA_WORKSPACE_ROOT
$env:VESTRA_WORKSPACE_ROOT = $root
$process = $null
function Start-Vestra {
  $script:process = Start-Process $Exe -ArgumentList "--autostart" -PassThru
  Start-Sleep -Seconds 15
  if ($script:process.HasExited) { throw 'Synthetic Vestra process exited unexpectedly' }
}
function Stop-Vestra {
  if ($script:process -and -not $script:process.HasExited) {
    Stop-Process -Id $script:process.Id
    $script:process.WaitForExit()
  }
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
for key, value in [('native.onboarded','1'), ('notch.hidden','false'), ('native.morning-brief.config',json.dumps(cfg))]:
    db.execute('INSERT INTO settings(key,value,updated_at) VALUES (?,?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value',(key,value,now))
db.execute("DELETE FROM settings WHERE key='native.morning-brief.state'")
db.execute("INSERT INTO notes(title,folder,tags,body,updated_at) VALUES (?,?,?,?,?)",('Synthetic brief fixture','Inbox','','- [ ] Check invoice\n- [ ] Review report\n- [ ] Call supplier\n- [x] Completed fixture',now))
db.commit()
'@
  python -c $seed $db
  if ($LASTEXITCODE -ne 0) { throw 'Synthetic brief seed failed' }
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
  "Windows executable: local source-only brief and exact persisted one-shot marker before/after restart PASS" |
    Tee-Object -FilePath (Join-Path $Out 'morning-brief-uat.txt')
} finally {
  Stop-Vestra
  $env:VESTRA_WORKSPACE_ROOT = $oldRoot
}

$ErrorActionPreference = "Continue"
$exe = "$PWD\native\target\debug\vestra-native.exe"
$out = "$PWD\out"; New-Item -ItemType Directory -Force $out | Out-Null
$env:APPDATA = "$PWD\home"; New-Item -ItemType Directory -Force $env:APPDATA | Out-Null
$env:TZ = "Asia/Jakarta"; Set-TimeZone -Id "SE Asia Standard Time"
function Emit([string]$path) {
  if (-not (Test-Path $path)) { "MISSING $path"; return }
  "@@IMG $(Split-Path $path -Leaf)"; [Convert]::ToBase64String([IO.File]::ReadAllBytes($path)) -split "(.{4000})" | Where-Object { $_ } | ForEach-Object { "@@ $_" }; "@@END"
}
$env:VX_SEED = $out
Start-Process $exe -ArgumentList "--tree", "$out\seed.json", "tasks" -Wait -NoNewWindow
$env:VX_SEED = $null
Get-ChildItem $out | Format-Table Name, Length
foreach ($f in "template-id", "export-id", "import-id", "template-en", "export-en") { Emit "$out\$f.xlsx" }
function Still([string]$name, [string]$page, [string]$size, [string]$lang, [string]$open, [string[]]$keys, [string]$theme = "dark") {
  $t = 0.6; $events = @()
  foreach ($k in $keys) { $events += @{ t = $t; key = $k }; $t += 0.7 }
  $events += @{ t = $t; type = "scroll"; x = 5; y = 5; dy = 0 }
  ConvertTo-Json @($events) | Set-Content "$out\$name.script.json"
  $env:VX_LANG = $lang; $env:VX_OPEN = $(if ($open) { $open } else { $null })
  $p = Start-Process $exe -ArgumentList "--script", "$out\$name.script.json", "--snap", "$out\$name.png", "--tree", "$out\$name.json", "--scale", "1.5", "--size", $size, "--theme", $theme, $page -NoNewWindow -PassThru
  if (-not $p.WaitForExit(90000)) { $p.Kill(); "TIMEOUT $name" }
  $env:VX_LANG = $null; $env:VX_OPEN = $null
  Emit "$out\$name.png"
}
function At([string]$name, [string]$key) {
  $tree = Get-Content "$out\$name.json" -Raw | ConvertFrom-Json
  $e = $tree.elements | Where-Object { $_.key -eq $key } | Select-Object -First 1
  if (-not $e) { throw "no $key in $name" }
  @([int]($e.rect[0] + $e.rect[2] / 2), [int]($e.rect[1] + $e.rect[3] / 2))
}
$db = "$env:APPDATA\com.vestra.productivity\workspace\.vestra\workspace.db"
function Tasks([string]$tag) { python -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); print(sys.argv[2], c.execute('select count(*), sum(deleted_at is null), sum(owner=\'Rina\') from tasks').fetchone())" $db $tag }
Copy-Item $env:APPDATA "$PWD\clean" -Recurse
Still "list-id" "tasks" "1000x680" "id" "" @()
Still "menu-id" "tasks" "1000x680" "id" "" @("excel")
Still "board-id" "scrum" "1180x760" "id" "" @("excel")
Still "preview-id" "tasks" "1000x680" "id" "$out\import-id.xlsx" @()
Still "preview-made-id" "tasks" "1000x680" "id" "$out\import-id.xlsx" @("excel-missing")
Still "errors-id" "tasks" "1000x680" "id" "$out\import-id.xlsx" @("excel-tab-error")
Still "narrow-id" "tasks" "640x560" "id" "$out\import-id.xlsx" @()
Still "narrow-menu-id" "scrum" "640x560" "id" "" @("excel")
Still "preview-en" "tasks" "1180x760" "en" "$out\import-en.xlsx" @()
Still "wrong-id" "tasks" "1000x680" "id" "$PWD\README.md" @()
Tasks "BEFORE"
Still "done-id" "tasks" "1000x680" "id" "$out\import-id.xlsx" @("excel-go")
Tasks "IMPORTED"
Remove-Item $env:APPDATA -Recurse -Force; Copy-Item "$PWD\clean" $env:APPDATA -Recurse
try { . check\window.ps1 } catch { "WINDOW FAILED $_"; $_.ScriptStackTrace }
exit 0

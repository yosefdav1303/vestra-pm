param([string]$New)
. "$PSScriptRoot\lib.ps1"
Install $New
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
python check/seed.py $db check/answer.md; if ($LASTEXITCODE) { throw "seed" }
python check/more.py $db
Theme "dark"
Open "assistant"; Rest 600 660; Shot "f-bot"; Words "bot"
Hit "^Tambah bot$" "Button"; Rest 600 660; Shot "f-add"; Words "add"
Hit "^Kucing$"; Shot "f-add-cat"; Keys "{ESC}"
Stop-Vestra; Open "assistant"
Hit "^Pengaturan$" "Button"; Rest 600 660; Shot "f-connectors"; Words "connectors"
Hit "Hubungkan.*GitHub|GitHub"; Shot "f-connector-github"; Words "github"; Keys "{ESC}"
Stop-Vestra; Open "assistant"
# A routine in a plain sentence, without a model.
Press 600 632; Type "setiap hari kerja jam 08.45 WIB cari lowongan IT Treasury di Indonesia dan kabari aku kalau ada yang baru"; Keys "{ENTER}"; Start-Sleep 4; Rest 600 560; Shot "f-routine-card"; Words "routine card"
Press 600 632; Type "jam 9, tambah Summit"; Keys "{ENTER}"; Start-Sleep 3; Rest 600 560; Shot "f-routine-change"
Press 600 632; Type "ya"; Keys "{ENTER}"; Start-Sleep 3; Rest 600 560; Shot "f-routine-on"; Words "routine on"
python -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); print('JOBS', [r for r in c.execute('SELECT * FROM bot_jobs')])" $db
Hit "Buka di Canvas"; Start-Sleep 3; Rest 600 660; Shot "f-canvas"; Words "canvas"
Stop-Vestra; Open "notes"; Rest 900 660; Shot "f-notes"; Words "notes"
Hit "Alur dari Bot"; Start-Sleep 2; Rest 900 660; Shot "f-note-flow"; Words "note flow"
Stop-Vestra; Open "tasks"; Rest 600 660; Shot "f-tasks"; Hit "^Excel$" "Button|MenuItem"; Shot "f-excel-menu"; Words "excel"
Stop-Vestra
foreach ($page in "home", "board", "projects", "canvas", "calendar", "files", "settings") { Open $page; Rest 600 660; Shot "f-page-$page"; Stop-Vestra }
Theme "light"; Open "assistant"; Rest 600 660; Shot "f-light-bot"; Hit "^Tambah bot$" "Button"; Shot "f-light-add"; Stop-Vestra
"alive check done"; exit 0

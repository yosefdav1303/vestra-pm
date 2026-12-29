param([string]$New, [string]$Model)
. "$PSScriptRoot\lib.ps1"
Install $New
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
python check/fill.py $db; if ($LASTEXITCODE) { throw "fill" }
python -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('UPDATE settings SET value=? WHERE key=?',(sys.argv[2],'provider.model')); c.commit()" $db $Model
function Last { python -c "import json,sqlite3,sys; v=json.loads(sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=?',('native.chats',)).fetchone()[0]); c=next(c for c in v['chats'] if c['id']==v['current']); print('TURNS',len(c['turns'])); print(('USER: ' if c['turns'][-1][0] else 'BOT: ')+c['turns'][-1][1])" $db }
function Say([string]$tag, [string]$words, [int]$most = 260) {
  Press 600 632; Type $words; Keys "{ENTER}"; $from = Get-Date; Start-Sleep 5; Shot "$tag-asked"
  do { Start-Sleep 5; $busy = Seen | Where-Object { $_.Current.Name -match "^(Hentikan|Berhenti|Stop)" } } while ($busy -and ((Get-Date) - $from).TotalSeconds -lt $most)
  "SAY $tag took {0:N0} s" -f ((Get-Date) - $from).TotalSeconds; Rest 300 560; Shot $tag; Last
}
$env:PYTHONIOENCODING = "utf-8"; [Console]::OutputEncoding = [Text.Encoding]::UTF8
Open "assistant"; Shot "ai-start"
Say "ai-talk" "stok semen tinggal berapa, dan cukup berapa hari?"
Say "ai-search" "ada lowongan treasury di Jakarta ga ya?"
Words "after search"
Say "ai-flow" "gambarkan alur pesanan toko dari pesanan masuk sampai dikirim"
Say "ai-remind" "ingatkan aku telepon pemasok besok jam 9 pagi"
Say "ai-routine" "setiap hari jam 7 pagi rangkum tugasku dan kabari di sini"
Say "ai-english" "Which of my tasks is open right now?"
Stop-Vestra; Open "assistant"; Rest 300 560; Shot "ai-restarted"; Last; Stop-Vestra; exit 0

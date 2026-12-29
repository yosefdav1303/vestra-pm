$env:PYTHONIOENCODING='utf-8'; Sql "SELECT id,title,status FROM tasks WHERE title LIKE '%truk%' OR title LIKE '%dokumen%'"
Stop-Vestra; Sql "UPDATE settings SET value='claude-tester' WHERE key='provider.model'"; ToBot
Ask "070" "tiap hari jam 17.03 kasih tau harga emas antam sama tugas gue yang belum kelar"

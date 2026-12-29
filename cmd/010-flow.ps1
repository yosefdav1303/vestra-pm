Hit "^claude-tester$" "Button"; Start-Sleep 1; Sql "SELECT key,value FROM settings WHERE key LIKE 'provider%' OR key LIKE 'ai.%'"
Hit "^Pindah antara" "Button"; Shot "010-menu"; Hit "^Vestra Bot" "MenuItem|Button|ListItem"; Start-Sleep 1; Shot "010-bot"
Ask "010" "tolong bikinin flow proses order di toko bangunan saya, dari pelanggan datang atau chat WA, cek stok, bayar, sampai barang dikirim. kalau stok habis pesan dulu ke supplier"

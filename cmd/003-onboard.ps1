Start-Job { $env:OLLAMA_HOST="127.0.0.1:11435"; $env:Path = [Environment]::GetEnvironmentVariable("Path","Machine")+";"+[Environment]::GetEnvironmentVariable("Path","User"); ollama pull qwen3.5:4b 2>&1 | Select-Object -Last 2 | Out-File "$using:out\pull.txt"; ollama list | Out-File "$using:out\pull.txt" -Append } | Out-Null
Hit "^Your name$" "Edit"; Put "David"; Hit "^Indonesia$" "Button"; Start-Sleep 1; Shot "003-id"
Hit "^(Mulai|Start using|Gunakan)" "Button"; Start-Sleep 2; Shot "003-home"
Hit "^Vestra Bot$"; Start-Sleep 2; Shot "003-bot"; Words "bot"

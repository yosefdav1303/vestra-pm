Stop-Vestra; Sql "UPDATE settings SET value='qwen3.5:4b' WHERE key='provider.model'"
$b = @{model="qwen3.5:4b";messages=@(@{role="user";content="Jawab satu kalimat: apa itu semen?"})} | ConvertTo-Json -Depth 5
Measure-Command { $r = Invoke-RestMethod http://127.0.0.1:11434/v1/chat/completions -Method Post -Body $b -ContentType "application/json"; $r.choices[0].message.content | Out-File "$out\local.txt" } | Select-Object TotalSeconds | Format-List
Get-Content "$out\local.txt"; Get-CimInstance Win32_Processor | Select-Object Name,NumberOfLogicalProcessors | Format-List

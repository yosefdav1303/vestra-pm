Words "doc" | Select-Object -Last 14; Get-ChildItem $env:APPDATA\com.vestra.productivity -Recurse -Include *.docx | Select-Object FullName,Length | Format-List

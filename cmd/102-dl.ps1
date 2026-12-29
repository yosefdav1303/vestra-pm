New-Item -ItemType Directory -Force next | Out-Null; gh run download 52494515836 --repo yosefdav1303/vestra-pm --dir next 2>&1; Get-ChildItem next -Recurse -Filter *.exe | Get-FileHash | Format-List

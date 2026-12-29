function Ask([string]$tag, [string]$words, [int]$most = 300) { Box; [System.Windows.Forms.SendKeys]::SendWait(($words -replace '([+^%~(){}\[\]])','{$1}')); Start-Sleep -Milliseconds 700; Keys "{ENTER}"; Start-Sleep 2; Shot "$tag-a"; Wait-Answer $most; Rest 500 300; Start-Sleep 1; Shot "$tag-b"; Last }
"typed by hand from now on"

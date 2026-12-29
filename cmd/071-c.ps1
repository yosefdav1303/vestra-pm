Hit "^Aktifkan rutinitas$" "Button"; Start-Sleep 1; Shot "071-on"; Get-Date
# Close the window with its own button, as a user does
Hit "^Tutup$" "Button"; Start-Sleep 1; [W]::Main(); Whole "071-closed"

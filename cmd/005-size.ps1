Get-Command Set-DisplayResolution | Out-String
Set-DisplayResolution -Width 1600 -Height 900 -Force
Start-Sleep 2
$script:WW = 1280; $script:HH = 800
function Place {
  $w = [IntPtr]::Zero; foreach ($i in 1..25) { $w = [W]::Main(); if ($w -ne [IntPtr]::Zero) { break }; Start-Sleep 1 }
  if ($w -eq [IntPtr]::Zero) { "NO VESTRA WINDOW"; return }
  Start-Sleep 1; [W]::SetWindowPos($w, [IntPtr]::Zero, 40, 30, $script:WW, $script:HH, 0) | Out-Null; [W]::SetForegroundWindow($w) | Out-Null; Start-Sleep -Milliseconds 700
  $c = New-Object W+R; $p = New-Object W+P; [W]::ClientToScreen($w, [ref]$p) | Out-Null; [W]::GetClientRect($w, [ref]$c) | Out-Null; $script:x = $p.x; $script:y = $p.y; $script:CW = $c.r; $script:CH = $c.b; "client $($c.r)x$($c.b) at $($p.x),$($p.y)"
}
function Shot([string]$name) {
  $b = New-Object System.Drawing.Bitmap $script:CW, $script:CH; $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($script:x, $script:y, 0, 0, $b.Size)
  $b.Save("$out\$name.png", [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $b.Dispose(); "@@IMG $name"
}
Place; Whole "005-whole"; Hit "^Hubungkan AI$" "Button"; Start-Sleep 2; Shot "005-connect"; Words "connect"
Get-Content "$out\pull.txt"

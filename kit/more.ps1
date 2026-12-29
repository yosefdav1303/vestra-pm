. "$PWD\kit\lib.ps1"
$ErrorActionPreference = "Continue"
function Shot([string]$name, [int]$w = 1000, [int]$h = 680) {
  $b = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($script:x, $script:y, 0, 0, $b.Size)
  $b.Save("$out\$name.png", [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $b.Dispose(); "@@IMG $name"
}
function Whole([string]$name) {
  $s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height
  $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $b.Save("$out\$name.png"); $g.Dispose(); $b.Dispose(); "@@IMG $name $($s.Width)x$($s.Height)"
}
function Find([string]$name, [string]$type = "") { Seen | Where-Object { $_.Current.Name -match $name -and $_.Current.ControlType.ProgrammaticName -match $type } }
function Box { $e = Find "." "Edit" | Sort-Object { $_.Current.BoundingRectangle.Y } | Select-Object -Last 1; if ($e) { $r = $e.Current.BoundingRectangle; [W]::SetCursorPos([int]($r.X + 40), [int]($r.Y + $r.Height / 2)) | Out-Null; Start-Sleep -Milliseconds 300; [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 80; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 500; "box: $($e.Current.Name)" } else { "no box found"; Press 600 632 } }
function Busy { [bool](Find "^(Hentikan|Berhenti|Stop|Hentikan jawaban|Stop answering)$" "Button") }
function Wait-Answer([int]$most = 300) { $from = Get-Date; Start-Sleep 3; while ((Busy) -and ((Get-Date) - $from).TotalSeconds -lt $most) { Start-Sleep 1 }; "answered after {0:N0} s, busy {1}" -f ((Get-Date) - $from).TotalSeconds, (Busy) }
function Last([int]$n = 2) { python -I "$PWD\kit\last.py" $db $n }
function Ask([string]$tag, [string]$words, [int]$most = 300) { Box; Put $words; Keys "{ENTER}"; Start-Sleep 2; Shot "$tag-a"; Wait-Answer $most; Rest 500 300; Start-Sleep 1; Shot "$tag-b"; Last }
function Sql([string]$q) { python -I "$PWD\kit\sql.py" $db $q }
function Wheel([int]$clicks, [int]$a = 600, [int]$b = 350) { Rest $a $b; [W]::mouse_event(0x800, 0, 0, [uint32]([BitConverter]::ToUInt32([BitConverter]::GetBytes([int](120 * $clicks)), 0)), [UIntPtr]::Zero); Start-Sleep -Milliseconds 700 }
"kit ready"

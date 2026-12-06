# Runs the built app on a Windows desktop and photographs the screen while the pointer
# moves over the Notch, so its shape and hover behaviour are seen on Windows itself.
param([string]$Exe = "native\target\release\vestra-native.exe", [string]$Out = "shots")
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Mouse {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  public static void Click() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
}
"@
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
function Shot([string]$name) {
  $bitmap = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $graphics.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
  $bitmap.Save((Join-Path $Out "$name.png"))
  $graphics.Dispose(); $bitmap.Dispose()
}
function Point([int]$x, [int]$y, [int]$wait = 900) {
  [Mouse]::SetCursorPos($x, $y) | Out-Null
  Start-Sleep -Milliseconds $wait
}
$middle = [int]($screen.Width / 2)
$env:VESTRA_NOTCH_LOG = "1"
$process = Start-Process $Exe -PassThru -RedirectStandardError (Join-Path $Out "notch.log")
Start-Sleep -Seconds 15
if ($process.HasExited) { throw "vestra-native exited with code $($process.ExitCode)" }
Point 200 600; Shot "01-idle"
# From below, as a pointer on its way to a browser tab would come.
Point $middle 120 300; Point $middle 60 300; Point $middle 20; Shot "02-from-below"
Point $middle 0; Shot "03-top-edge"
Point $middle 150; Shot "04-inside-panel"
Point ($middle - 150) 370 400; [Mouse]::Click(); Start-Sleep -Milliseconds 900; Shot "05-clicked-tab"
Point 200 600 1500; Shot "06-left"
"Screen: $($screen.Width)x$($screen.Height)" | Out-File (Join-Path $Out "info.txt")
Stop-Process -Id $process.Id

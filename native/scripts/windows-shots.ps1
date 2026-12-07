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
function Burst([string]$name) {
  $area = New-Object System.Drawing.Rectangle ([int]($screen.Width / 2) - 300), 0, 600, 480
  $bitmap = New-Object System.Drawing.Bitmap $area.Width, $area.Height
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $graphics.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
  $bitmap.Save((Join-Path $Out "$name.png"))
  $graphics.Dispose(); $bitmap.Dispose()
}
function Point([int]$x, [int]$y, [int]$wait = 900) {
  [Mouse]::SetCursorPos($x, $y) | Out-Null
  Start-Sleep -Milliseconds $wait
}
$middle = [int]($screen.Width / 2)
$env:VESTRA_NOTCH_LOG = "1"
$env:RUNE_GPU_LOG = "1"
$env:RUNE_FRAME_LOG = Join-Path $Out "frames.jsonl"
$process = Start-Process $Exe -PassThru -RedirectStandardError (Join-Path $Out "notch.log")
Start-Sleep -Seconds 15
if ($process.HasExited) { throw "vestra-native exited with code $($process.ExitCode)" }
Point 200 600; Shot "01-idle"
# From below, as a pointer on its way to a browser tab would come.
Point $middle 120 300; Point $middle 60 300; Point $middle 20; Shot "02-from-below"
# Frame by frame while it opens from the top edge: the shape must never show as a box.
[Mouse]::SetCursorPos($middle, 0) | Out-Null
foreach ($frame in 1..12) { Burst ("03-opening-{0:d2}" -f $frame) }
Point $middle 0; Shot "03-top-edge"
Point $middle 150; Shot "04-inside-panel"
Point ($middle - 150) 370 400; [Mouse]::Click(); Start-Sleep -Milliseconds 900; Shot "05-clicked-tab"
Point 200 600 1500; Shot "06-left"
Stop-Process -Id $process.Id

# Each Notch setting in turn, on a workspace the old app left a project and a chat in.
$workspace = Join-Path $env:APPDATA "com.vestra.productivity\workspace"
function Setting([string]$style, [string]$size, [string]$behavior) {
  $code = @"
import sqlite3, sys, time
c = sqlite3.connect(sys.argv[1])
now = int(time.time())
for key, value in zip(('notch.style', 'notch.size', 'notch.behavior'), sys.argv[2:5]):
    c.execute('INSERT INTO settings(key, value, updated_at) VALUES (?, ?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value', (key, value, now))
if not c.execute('SELECT 1 FROM projects').fetchone():
    c.execute('INSERT INTO projects(name, created_at, updated_at) VALUES (?, ?, ?)', ('Old project', now, now))
c.commit()
"@
  python -c $code (Join-Path $workspace ".vestra\workspace.db") $style $size $behavior
  if ($LASTEXITCODE -ne 0) { throw "could not write the Notch settings" }
}
'{"chats":[{"id":1,"title":"Old chat","at":1,"messages":[{"id":1,"role":"user","text":"hi"},{"id":2,"role":"assistant","text":"hello from 0.6"}]}],"archived":[],"activeId":1,"folders":[]}' |
  Out-File -Encoding utf8NoBOM (Join-Path $workspace ".vestra\assistant-history.json")
$number = 7
foreach ($case in @(@("glass", "0.85", "always"), @("island", "1.2", "hide"), @("bar", "1.4", "dodge"), @("island", "1", "always"), @("bar", "1", "dodge"), @("bar", "1", "dodge", "pass"), @("island", "1", "always", "pass"))) {
  Setting $case[0] $case[1] $case[2]
  $name = "{0}-{1}-{2}" -f $case[0], $case[1], $case[2]
  if ($case.Count -gt 3) { $env:VESTRA_NOTCH_PASS = "1"; $name += "-pass" } else { Remove-Item Env:VESTRA_NOTCH_PASS -ErrorAction SilentlyContinue }
  $env:RUNE_FRAME_LOG = Join-Path $Out "frames-$name.jsonl"
  $process = Start-Process $Exe -PassThru -RedirectStandardError (Join-Path $Out "notch-$name.log")
  Start-Sleep -Seconds 12
  if ($process.HasExited) { throw "vestra-native exited with code $($process.ExitCode)" }
  Point 200 600; Shot ("{0:d2}-{1}-idle" -f $number, $name)
  Point $middle 120 300; Point $middle 60 300; Point $middle 20 1200; Shot ("{0:d2}-{1}-from-below" -f ($number + 1), $name)
  Point $middle 0 1200; Shot ("{0:d2}-{1}-top-edge" -f ($number + 2), $name)
  Point $middle 150 1200; Shot ("{0:d2}-{1}-inside" -f ($number + 3), $name)
  Point 200 600 4000; Shot ("{0:d2}-{1}-left" -f ($number + 4), $name)
  $number += 5
  Stop-Process -Id $process.Id
  Start-Sleep -Seconds 2
}
"Screen: $($screen.Width)x$($screen.Height)" | Out-File (Join-Path $Out "info.txt")

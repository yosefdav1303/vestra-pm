# Samples the app's memory and handles while one scenario repeats, so steady growth shows.
param([string]$Exe, [string]$Scenario, [int]$Minutes = 5)
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class U {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern int GetGuiResources(IntPtr p, int kind);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int c);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out R r);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  public struct R { public int L, T, Right, B; }
  public static void Click(IntPtr w, int x, int y) { R r; GetWindowRect(w, out r); SetCursorPos(r.L + x, r.T + y); System.Threading.Thread.Sleep(80); mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero); }
}
"@
$env:VESTRA_WORKSPACE_ROOT = Join-Path $env:RUNNER_TEMP "soak-workspace"
$env:RUNE_GPU_LOG = "1"
if ($Scenario -like "*cpu*") { $env:VESTRA_NOTCH_CPU = "1" }
if (Get-Command Set-DisplayResolution -ErrorAction SilentlyContinue) { Set-DisplayResolution -Width 1920 -Height 1080 -Force }
if ($Scenario -in "widgets", "main-images", "main-pages") {
  $first = Start-Process $Exe -PassThru; Start-Sleep 8; Stop-Process -Id $first.Id; Start-Sleep 1
  python (Join-Path $PSScriptRoot "soak-seed.py") $env:VESTRA_WORKSPACE_ROOT $Scenario
}
if ($Scenario -like "*media") { $media = Start-Process powershell -PassThru -NoNewWindow -ArgumentList "-NoProfile", "-File", (Join-Path $PSScriptRoot "fake-media.ps1") }
$start = @{ FilePath = $Exe; PassThru = $true; RedirectStandardError = "err.log" }
if ($Scenario -like "notch*" -or $Scenario -eq "widgets") { $start.ArgumentList = "--autostart" }
$process = Start-Process @start
$middle = [int]([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width / 2)
[U]::SetCursorPos(200, 600) | Out-Null
$clock = [System.Diagnostics.Stopwatch]::StartNew()
$next = 10
$round = 0
while ($clock.Elapsed.TotalMinutes -lt $Minutes) {
  if ($Scenario -eq "notch-hover" -and $clock.Elapsed.TotalSeconds -gt 15) {
    [U]::SetCursorPos($middle, 12) | Out-Null; Start-Sleep -Milliseconds 1100
    [U]::SetCursorPos(200, 700) | Out-Null; Start-Sleep -Milliseconds 1100
    $round++
  } elseif ($Scenario -eq "main-focus" -and $clock.Elapsed.TotalSeconds -gt 15) {
    $main = [U]::FindWindow($null, "Vestra")
    [U]::ShowWindow($main, 6) | Out-Null; Start-Sleep -Milliseconds 700
    [U]::ShowWindow($main, 9) | Out-Null; Start-Sleep -Milliseconds 700
    $round++
  } elseif ($Scenario -like "main-images" -and $clock.Elapsed.TotalSeconds -gt 12) {
    $main = [U]::FindWindow($null, "Vestra")
    if ($round -eq 0) { [U]::Click($main, 63, 117); Start-Sleep 1 }
    [U]::Click($main, 63, 228); Start-Sleep 5; [U]::Click($main, 63, 255); Start-Sleep 2; $round++
  } elseif ($Scenario -like "main-pages" -and $clock.Elapsed.TotalSeconds -gt 12) {
    $main = [U]::FindWindow($null, "Vestra")
    foreach ($y in 90, 117, 144, 171) { [U]::Click($main, 63, $y); Start-Sleep -Milliseconds 300 }; $round++
  } else { Start-Sleep -Milliseconds 500 }
  if ($clock.Elapsed.TotalSeconds -ge $next) {
    $process.Refresh()
    if ($process.HasExited) { Get-Content err.log; throw "exited $($process.ExitCode)" }
    "{0} t={1,4:N0}s round={2,4} ws={3,7:N1} private={4,7:N1} handles={5} threads={6} gdi={7} user={8} cpu={9:N1}" -f $Scenario, $clock.Elapsed.TotalSeconds, $round, ($process.WorkingSet64 / 1MB), ($process.PrivateMemorySize64 / 1MB), $process.HandleCount, $process.Threads.Count, [U]::GetGuiResources($process.Handle, 0), [U]::GetGuiResources($process.Handle, 1), $process.TotalProcessorTime.TotalSeconds
    $next += 20
  }
}
Add-Type -AssemblyName System.Drawing
$area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $shot = New-Object System.Drawing.Bitmap $area.Width, $area.Height
[System.Drawing.Graphics]::FromImage($shot).CopyFromScreen(0, 0, 0, 0, $shot.Size); $shot.Save("shot.png")
Stop-Process -Id $process.Id
Get-Content err.log | Select-Object -First 40

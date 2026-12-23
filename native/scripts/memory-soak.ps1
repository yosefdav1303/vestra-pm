# Samples the app's memory and handles while one scenario repeats, so steady growth shows.
param([string]$Exe, [string]$Scenario, [int]$Minutes = 8)
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class U {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern int GetGuiResources(IntPtr p, int kind);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int c);
}
"@
$env:VESTRA_WORKSPACE_ROOT = Join-Path $env:RUNNER_TEMP "soak-workspace"
$env:RUNE_GPU_LOG = "1"
if ($Scenario -like "*cpu*") { $env:VESTRA_NOTCH_CPU = "1" }
$start = @{ FilePath = $Exe; PassThru = $true; RedirectStandardError = "err.log" }
if ($Scenario -like "notch*") { $start.ArgumentList = "--autostart" }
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
  } else { Start-Sleep -Milliseconds 500 }
  if ($clock.Elapsed.TotalSeconds -ge $next) {
    $process.Refresh()
    if ($process.HasExited) { Get-Content err.log; throw "exited $($process.ExitCode)" }
    "{0} t={1,4:N0}s round={2,4} ws={3,7:N1} private={4,7:N1} handles={5} threads={6} gdi={7} user={8} cpu={9:N1}" -f $Scenario, $clock.Elapsed.TotalSeconds, $round, ($process.WorkingSet64 / 1MB), ($process.PrivateMemorySize64 / 1MB), $process.HandleCount, $process.Threads.Count, [U]::GetGuiResources($process.Handle, 0), [U]::GetGuiResources($process.Handle, 1), $process.TotalProcessorTime.TotalSeconds
    $next += 20
  }
}
Stop-Process -Id $process.Id
Get-Content err.log | Select-Object -First 40

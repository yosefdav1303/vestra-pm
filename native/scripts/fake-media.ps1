# Publishes a playing song with cover art to Windows, changing track every 20 seconds.
param([int]$Minutes = 6)
$null = [Windows.Media.Playback.MediaPlayer, Windows.Media, ContentType = WindowsRuntime]
$null = [Windows.Media.SystemMediaTransportControls, Windows.Media, ContentType = WindowsRuntime]
$null = [Windows.Storage.Streams.RandomAccessStreamReference, Windows.Storage.Streams, ContentType = WindowsRuntime]
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
Add-Type -AssemblyName System.Drawing, System.Runtime.WindowsRuntime
$bitmap = New-Object System.Drawing.Bitmap 1200, 1200
$g = [System.Drawing.Graphics]::FromImage($bitmap); $random = New-Object Random 1
foreach ($i in 1..3000) { $b = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb($random.Next(256), $random.Next(256), $random.Next(256))); $g.FillRectangle($b, $random.Next(1200), $random.Next(1200), 60, 60); $b.Dispose() }
$file = Join-Path $env:TEMP "cover.jpg"; $bitmap.Save($file, [System.Drawing.Imaging.ImageFormat]::Jpeg)
$wait = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
$task = $wait.MakeGenericMethod([Windows.Storage.StorageFile]).Invoke($null, @([Windows.Storage.StorageFile]::GetFileFromPathAsync($file))); $task.Wait()
$player = New-Object Windows.Media.Playback.MediaPlayer
$player.CommandManager.IsEnabled = $false
$smtc = $player.SystemMediaTransportControls
$smtc.IsEnabled = $true; $smtc.IsPlayEnabled = $true; $smtc.IsPauseEnabled = $true
$end = (Get-Date).AddMinutes($Minutes); $n = 0
while ((Get-Date) -lt $end) {
  $n++
  $u = $smtc.DisplayUpdater; $u.Type = [Windows.Media.MediaPlaybackType]::Music
  $u.MusicProperties.Title = "Track $n"; $u.MusicProperties.Artist = "Soak"
  $u.Thumbnail = [Windows.Storage.Streams.RandomAccessStreamReference]::CreateFromFile($task.Result)
  $u.Update(); $smtc.PlaybackStatus = [Windows.Media.MediaPlaybackStatus]::Playing
  "track $n"; Start-Sleep -Seconds 20
}

param([string]$Path,[string]$Pattern)
$ErrorActionPreference="Stop"
# Windows PowerShell (Desktop) can await local WinRT OCR without network access.
Add-Type -AssemblyName System.Runtime.WindowsRuntime
[Windows.Storage.StorageFile, Windows.Storage, ContentType=WindowsRuntime] | Out-Null
[Windows.Storage.FileAccessMode, Windows.Storage, ContentType=WindowsRuntime] | Out-Null
[Windows.Storage.Streams.IRandomAccessStream, Windows.Storage.Streams, ContentType=WindowsRuntime] | Out-Null
[Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics.Imaging, ContentType=WindowsRuntime] | Out-Null
[Windows.Graphics.Imaging.SoftwareBitmap, Windows.Graphics.Imaging, ContentType=WindowsRuntime] | Out-Null
[Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType=WindowsRuntime] | Out-Null
[Windows.Media.Ocr.OcrResult, Windows.Foundation, ContentType=WindowsRuntime] | Out-Null
[Windows.Globalization.Language, Windows.Globalization, ContentType=WindowsRuntime] | Out-Null
$asTask=([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {$_.Name -eq "AsTask" -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq ('IAsyncOperation'+[char]96+'1')} | Select-Object -First 1)
if (-not $asTask) { throw "WinRT AsTask overload unavailable" }
function Await($op,[Type]$type) {
  $task=$asTask.MakeGenericMethod($type).Invoke($null,@($op))
  $task.Wait(-1) | Out-Null
  return $task.Result
}
$f=Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($Path)) ([Windows.Storage.StorageFile])
$stream=Await ($f.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
$d=Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$b=Await ($d.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
$engine=[Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage([Windows.Globalization.Language]::new("en-US"))
if (-not $engine) { $engine=[Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages() }
if (-not $engine) { throw "No local Windows OCR language available" }
$r=Await ($engine.RecognizeAsync($b)) ([Windows.Media.Ocr.OcrResult])
if ($Pattern -eq "__ALL__") { foreach($line in $r.Lines){ $box=$line.Words[0].BoundingRect; Write-Output ("[{0},{1}] {2}" -f [int]$box.X,[int]$box.Y,$line.Text) }; return }
$matchesList=@()
foreach ($line in $r.Lines) {
  $words=@($line.Words)
  for ($i=0; $i -lt $words.Count; $i++) {
    for ($n=1; $n -le [Math]::Min(5,$words.Count-$i); $n++) {
      $part=@($words[$i..($i+$n-1)])
      $phrase=($part | ForEach-Object {$_.Text}) -join " "
      if ($phrase -match ("^"+$Pattern+"$")) {
        $left=($part | ForEach-Object {$_.BoundingRect.X} | Measure-Object -Minimum).Minimum
        $right=($part | ForEach-Object {$_.BoundingRect.X+$_.BoundingRect.Width} | Measure-Object -Maximum).Maximum
        $top=($part | ForEach-Object {$_.BoundingRect.Y} | Measure-Object -Minimum).Minimum
        $bottom=($part | ForEach-Object {$_.BoundingRect.Y+$_.BoundingRect.Height} | Measure-Object -Maximum).Maximum
        $matchesList+=@{text=$phrase;x=[int](($left+$right)/2);y=[int](($top+$bottom)/2)}
      }
    }
  }
}
if ($matchesList.Count -ne 1) { throw "Expected one exact OCR button match, got $($matchesList.Count): $($r.Text)" }
$matchesList[0] | ConvertTo-Json -Compress

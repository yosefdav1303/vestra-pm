# Packs the Store build of Vestra as an unsigned x64 .msix with the Windows SDK's MakeAppx.
# Run from native/ after: cargo build --release --locked --features store
# Identity values come from the environment (repository variables or secrets); unset ones get
# clearly fake placeholders so the build still runs.
$ErrorActionPreference = "Stop"

function ValueOr($value, $fallback) {
  if ([string]::IsNullOrWhiteSpace($value)) { $fallback } else { $value.Trim() }
}
function Escape([string]$text) { [System.Security.SecurityElement]::Escape($text) }

$name = ValueOr $env:MSIX_IDENTITY_NAME "VestraPM.Placeholder"
$publisher = ValueOr $env:MSIX_PUBLISHER "CN=00000000-0000-0000-0000-PLACEHOLDER"
$publisherDisplay = ValueOr $env:MSIX_PUBLISHER_DISPLAY_NAME "Placeholder Publisher"
$display = ValueOr $env:MSIX_DISPLAY_NAME "Vestra"
if ($name -eq "VestraPM.Placeholder" -or $publisher -like "*PLACEHOLDER*" -or $publisherDisplay -eq "Placeholder Publisher") {
  Write-Warning "MSIX identity uses placeholder values. Set the repository variables MSIX_IDENTITY_NAME, MSIX_PUBLISHER and MSIX_PUBLISHER_DISPLAY_NAME from Partner Center before submitting."
}
if ($publisher -notlike "CN=*") { throw "MSIX_PUBLISHER must start with CN= (got a value that does not)." }

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Pre-release test builds cannot be packaged for Microsoft Store. Use the explicitly versioned NSIS test installer." }
$parts = @($version.Split('.'))
while ($parts.Count -lt 3) { $parts += "0" }
# Store packages use four parts, and the last part must be 0.
$msixVersion = "$($parts[0]).$($parts[1]).$($parts[2]).0"

$layout = "msix\layout"
if (Test-Path $layout) { Remove-Item -Recurse -Force $layout }
New-Item -ItemType Directory -Force -Path "$layout\Assets" | Out-Null
Copy-Item "target\release\vestra-native.exe" "$layout\Vestra.exe"
Copy-Item "assets\OFL-DMSans.txt", "assets\OFL-Manrope.txt" $layout

python msix\make-logos.py assets\icon.png "$layout\Assets"
if ($LASTEXITCODE -ne 0) { throw "Could not write the MSIX logos." }

$manifest = Get-Content -Raw msix\AppxManifest.xml
$manifest = $manifest.Replace("@IDENTITY_NAME@", (Escape $name))
$manifest = $manifest.Replace("@PUBLISHER@", (Escape $publisher))
$manifest = $manifest.Replace("@PUBLISHER_DISPLAY_NAME@", (Escape $publisherDisplay))
$manifest = $manifest.Replace("@DISPLAY_NAME@", (Escape $display))
$manifest = $manifest.Replace("@VERSION@", $msixVersion)
[System.IO.File]::WriteAllText("$PWD\$layout\AppxManifest.xml", $manifest, (New-Object System.Text.UTF8Encoding $false))

$kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
$makeappx = Get-ChildItem -Path $kits -Recurse -Filter makeappx.exe |
  Where-Object { $_.FullName -like "*\x64\makeappx.exe" } |
  Sort-Object FullName -Descending | Select-Object -First 1
if (-not $makeappx) { throw "MakeAppx.exe was not found in the Windows SDK." }

$out = "Vestra_" + $msixVersion + "_x64.msix"
& $makeappx.FullName pack /d $layout /p $out /o
if ($LASTEXITCODE -ne 0) { throw "MakeAppx failed with code $LASTEXITCODE" }
Write-Output "Packed $out (Identity Name=$name, Version=$msixVersion)"

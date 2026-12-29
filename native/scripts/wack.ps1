# Runs the Windows App Certification Kit on the packed MSIX and writes wack-report.xml / wack-report.txt.
# WACK installs the package, so the package is signed for the test with a temporary certificate whose
# subject equals the manifest publisher. The uploaded artifact stays unsigned.
$ErrorActionPreference = "Continue"
$note = "$PWD\wack-report.txt"
function Say($text) { $text | Tee-Object -FilePath $note -Append }
Remove-Item $note, wack-report.xml -ErrorAction SilentlyContinue

$appcert = Get-ChildItem -Path "${env:ProgramFiles(x86)}\Windows Kits\10\App Certification Kit" -Filter appcert.exe -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $appcert) { Say "appcert.exe (Windows App Certification Kit) is not installed on this runner."; exit 0 }

$source = Get-ChildItem -Filter "Vestra_*_x64.msix" | Select-Object -First 1
if (-not $source) { Say "No MSIX to test."; exit 0 }
$copy = "$env:RUNNER_TEMP\wack-test.msix"
Copy-Item $source.FullName $copy -Force
$publisher = ([xml](Get-Content -Raw msix\layout\AppxManifest.xml)).Package.Identity.Publisher

try {
  $cert = New-SelfSignedCertificate -Type Custom -Subject $publisher -KeyUsage DigitalSignature -FriendlyName "Vestra WACK test" -CertStoreLocation "Cert:\CurrentUser\My" -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
  $pfx = "$env:RUNNER_TEMP\wack.pfx"
  $password = ConvertTo-SecureString -String "wack" -Force -AsPlainText
  Export-PfxCertificate -Cert $cert -FilePath $pfx -Password $password | Out-Null
  $cer = Export-Certificate -Cert $cert -FilePath "$env:RUNNER_TEMP\wack.cer"
  Import-Certificate -FilePath $cer.FullName -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
  $signtool = Get-ChildItem -Path "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter signtool.exe | Where-Object { $_.FullName -like "*\x64\signtool.exe" } | Sort-Object FullName -Descending | Select-Object -First 1
  & $signtool.FullName sign /fd SHA256 /f $pfx /p wack $copy
  if ($LASTEXITCODE -ne 0) { Say "Could not sign the test copy (exit $LASTEXITCODE)."; exit 0 }
} catch {
  Say "Could not prepare a signed test copy: $($_.Exception.Message)"
  exit 0
}

& $appcert.FullName reset
& $appcert.FullName test -appxpackagepath $copy -reportoutputpath "$PWD\wack-report.xml"
Say "appcert exit code: $LASTEXITCODE"
if (Test-Path wack-report.xml) {
  Get-Content wack-report.xml | Select-String -Pattern 'OVERALL_RESULT' | ForEach-Object { Say $_.Line.Trim() }
} else {
  Say "WACK wrote no report."
}
exit 0

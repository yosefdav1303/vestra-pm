$ErrorActionPreference="Stop"
$lo=Join-Path $env:ProgramFiles "LibreOffice\program\soffice.com"
if(-not(Test-Path $lo)){
  choco install libreoffice-fresh --yes --no-progress --execution-timeout=600
  if($LASTEXITCODE -ne 0){throw "LibreOffice not available in disposable runner; application roundtrip blocked"}
}
if(-not(Test-Path $lo)){ $lo=Join-Path $env:ProgramFiles "LibreOffice\program\soffice.exe" }
if(-not(Test-Path $lo)){throw "LibreOffice not available after installation"}
& $lo --version
$profile=(Join-Path $PWD "lo-profile")
$uri=([System.Uri]$profile).AbsoluteUri
$out=(New-Item -ItemType Directory -Force lo-roundtrip).FullName
foreach($name in "m1-forecast.pptx","m1-forecast-edit-probe.pptx"){
 $src=(Resolve-Path $name).Path
 $hash=(Get-FileHash $src -Algorithm SHA256).Hash
 $stdout=Join-Path $PWD ("m1-lo-"+$name+".txt")
 $stderr=Join-Path $PWD ("m1-lo-"+$name+".err.txt")
 & $lo "-env:UserInstallation=$uri" --headless --nologo --nodefault --nofirststartwizard --convert-to pptx --outdir $out $src 1>$stdout 2>$stderr
 if($LASTEXITCODE -ne 0){Get-Content $stdout,$stderr;throw "LibreOffice open/resave failed for $name"}
 Get-Content $stdout,$stderr
 if(-not(Test-Path (Join-Path $out $name))){throw "LibreOffice did not produce roundtrip $name"}
 if((Get-FileHash $src -Algorithm SHA256).Hash -ne $hash){throw "Original presentation altered"}
}
python check/m1-lo-verify.py
if($LASTEXITCODE -ne 0){throw "LibreOffice roundtrip changed native chart data or lost editable workbook"}

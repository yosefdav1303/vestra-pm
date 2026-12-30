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
if($LASTEXITCODE -ne 0){throw "LibreOffice open/resave changed chart data"}
$unoPython=Join-Path $env:ProgramFiles "LibreOffice\program\python.exe"
if(-not(Test-Path $unoPython)){
 $found=@(Get-ChildItem (Join-Path $env:ProgramFiles "LibreOffice\program") -Recurse -Filter "python.exe" -ErrorAction SilentlyContinue)
 if($found.Count -gt 0){$unoPython=$found[0].FullName}
}
if(-not(Test-Path $unoPython)){throw "LibreOffice bundled UNO Python unavailable; actual chart edit blocked"}
$source=(Resolve-Path "m1-forecast.pptx").Path
$originalHash=(Get-FileHash $source -Algorithm SHA256).Hash
$target=python -c "from pptx import Presentation; p=Presentation('m1-forecast.pptx'); print(next(s.chart for l in p.slides for s in l.shapes if s.has_chart).series[1].values[-1])"
if($LASTEXITCODE -ne 0){throw "Could not find target synthetic chart point"}
$server=Join-Path $env:ProgramFiles "LibreOffice\program\soffice.exe"
$unoProfile=([System.Uri](Join-Path $PWD "lo-uno-profile")).AbsoluteUri
$proc=Start-Process $server -ArgumentList @("-env:UserInstallation=$unoProfile","--headless","--nologo","--nodefault","--nofirststartwizard","--accept=socket,host=127.0.0.1,port=20123;urp;StarOffice.ComponentContext") -PassThru
try{
 & $unoPython check/m1-lo-edit.py $source $target (Join-Path $PWD "m1-lo-native-edit.pptx")
 if($LASTEXITCODE -ne 0){throw "LibreOffice actual UNO chart edit failed or blocked"}
 if((Get-FileHash $source -Algorithm SHA256).Hash -ne $originalHash){throw "Original presentation altered"}
 python check/m1-lo-verify.py
 if($LASTEXITCODE -ne 0){throw "LibreOffice actual edit roundtrip changed unexpected chart data"}
}finally{
 if($proc -and -not $proc.HasExited){Stop-Process -Id $proc.Id -Force}
}


# All output is synthetic. Never package/upload the source-built executable here.
$ErrorActionPreference='Stop'
if(-not $env:GITHUB_ACTIONS){throw 'Synthetic Windows diagnostic restricted to CI'}
Add-Type -AssemblyName System.Drawing
$out=Join-Path $PWD 'receipt-ocr-visual-evidence';New-Item -ItemType Directory -Path $out|Out-Null
$fc=@()
function Fixture([string]$name,[string]$family,[single]$px,[string[]]$lines,[single]$angle=0,[bool]$positive=$true,[bool]$damage=$false,[int]$width=800,[int]$height=510){
    $bmp=[Drawing.Bitmap]::new($width,$height);$g=[Drawing.Graphics]::FromImage($bmp);$font=[Drawing.Font]::new($family,$px,[Drawing.FontStyle]::Regular,[Drawing.GraphicsUnit]::Pixel)
    try{if($font.FontFamily.Name -ne $family){throw "Unexpected font fallback for $family"};$g.Clear([Drawing.Color]::White);$g.TextRenderingHint=[Drawing.Text.TextRenderingHint]::AntiAliasGridFit;$g.TranslateTransform([single]($width/2),[single]($height/2));$g.RotateTransform($angle);$g.TranslateTransform([single](-$width/2),[single](-$height/2));$y=[single](55*$height/510);foreach($line in $lines){$g.DrawString($line,$font,[Drawing.Brushes]::Black,[single](45*$width/800),$y);$y+=[single](64*$height/510)};if($damage){$g.FillRectangle([Drawing.Brushes]::White,270,180,180,40)};$bmp.Save((Join-Path $out "$name.png"),[Drawing.Imaging.ImageFormat]::Png)}finally{$font.Dispose();$g.Dispose();$bmp.Dispose()}
    $script:fc += "$name`t$(if($positive){'1'}else{'0'})`t$($lines -join '|')"
}
$a=@('TOKO MATERIAL DEMO','TANGGAL 30/12/2026','SEMEN 2 X 50000 100000','PASIR 1 X 25000 25000','TOTAL 125000')
$b=@('MATERIAL UTAMA','TANGGAL 18/11/2026','BATA 3 X 18000 54000','CAT 2 X 28000 56000','TOTAL 110000')
$c=@('TOKO BARU','TANGGAL 05/10/2026','BESI 4 X 32500 130000','PIPA 3 X 17500 52500','TOTAL 182500')
$d=@('TOKO CONTOH','TANGGAL 21/09/2026','KABEL 2 X 37500 75000','SAKLAR 4 X 12500 50000','TOTAL 125000')
Fixture 'original-consolas' 'Consolas' 26 $a
Fixture 'original-plus3' 'Consolas' 26 $a 3
Fixture 'original-minus4' 'Consolas' 26 $a -4
Fixture 'independent-arial' 'Arial' 24 $b
Fixture 'independent-arial-minus2.5' 'Arial' 24 $b -2.5
Fixture 'independent-courier' 'Courier New' 24 $c
Fixture 'independent-courier-plus4' 'Courier New' 24 $c 4
Fixture 'independent-segoe' 'Segoe UI' 28 $d
Fixture 'independent-segoe-plus1.5' 'Segoe UI' 28 $d 1.5
Fixture 'independent-arial-lowres' 'Arial' 20 $b 0 $true $false 640 400
Fixture 'independent-segoe-hires' 'Segoe UI' 34 $d 0 $true $false 1000 640
Fixture 'missing-total' 'Consolas' 26 $a[0..3] 0 $false
Fixture 'conflicting-total' 'Arial' 24 ($b+@('TOTAL 999999')) 0 $false
Fixture 'occluded-item' 'Consolas' 26 $a 0 $false $true
$fc|Set-Content (Join-Path $out 'fixtures.tsv') -Encoding utf8NoBOM
$bundle=[IO.Path]::GetFullPath((Join-Path $PWD 'native\ocr-stage'))
& cargo run --locked --release --manifest-path .github/receipt-ocr-visual-check/Cargo.toml -- $bundle $out
if($LASTEXITCODE -ne 0){throw 'Synthetic accuracy diagnostic failed to complete'}
Get-Content (Join-Path $out 'comparison.tsv')|Write-Host

# Build only the pinned source components needed by the local receipt preview.
# Never download a prebuilt OCR executable. No network is used by the runtime.
[CmdletBinding()]
param([string]$Stage = (Join-Path $PSScriptRoot '..\ocr-stage'))
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS -or -not $env:RUNNER_TEMP -or -not $env:GITHUB_ENV) { throw 'Pinned staging is restricted to the Windows CI environment' }
$Stage = [IO.Path]::GetFullPath($Stage)
if (Test-Path $Stage) { throw 'OCR stage must be new' }
$work = Join-Path $env:RUNNER_TEMP ('vestra-receipt-ocr-' + [Guid]::NewGuid().ToString('N'))
$prefix = Join-Path $work 'prefix'
New-Item -ItemType Directory -Path $work, $Stage, "$Stage\tessdata", "$Stage\licenses" | Out-Null
$components = @(
    @{name='zlib'; repo='madler/zlib'; rev='99623ef7097352da7993ba614161fd6a311e046e'; version='1.4'; sha='f0d590dd90243a12f551ee13359bf6c634249c55b316fa2b7dbecabe7ae9a904'; license='LICENSE'},
    @{name='libpng'; repo='pnggroup/libpng'; rev='cd952f49f95bb27154ae77dbb103032d95f6e580'; version='1.6.59'; sha='ef1bccad2b2a58eb3c09e06ffe3b72b8604abda8b5011e4c4bb5391989040f26'; license='LICENSE'},
    @{name='leptonica'; repo='DanBloomberg/leptonica'; rev='13275a278eb55b5746e33f95fbf5a2c8f604b3ab'; version='1.87.0'; sha='e72242133adf678e8584081a506ca3a665c8f6f6de8c3fe7b47d1d5fcf9a4ce4'; license='leptonica-license.txt'},
    @{name='tesseract'; repo='tesseract-ocr/tesseract'; rev='fd17c671c51d6f752f5497345b8cd789297042a6'; version='5.5.6'; sha='4db5e15f270712bb7a86926c478a2bcf2aea4cd90f7ff20f333237742f8b3547'; license='LICENSE'}
)
function Fetch([string]$url, [string]$target, [string]$sha) {
    Invoke-WebRequest -UseBasicParsing -TimeoutSec 180 -Uri $url -OutFile $target
    if ((Get-FileHash -Algorithm SHA256 $target).Hash.ToLowerInvariant() -ne $sha) { throw "Pinned OCR source hash mismatch: $target" }
}
function Run([string]$program,[string[]]$argsList) {
    & $program @argsList
    if ($LASTEXITCODE -ne 0) { throw "Failed: $program ($LASTEXITCODE)" }
}
try {
    # Runner images can upgrade Visual Studio. Select only a known generator supported
    # by the actual installed compiler *and* CMake, pin its instance, record versions.
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $vsJson = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -format json -utf8
    if ($LASTEXITCODE -ne 0) { throw 'Cannot inspect installed Visual Studio C++ compiler' }
    $vsRows = @(($vsJson -join "`n") | ConvertFrom-Json)
    if ($vsRows.Count -ne 1) { throw 'Expected one installed Visual Studio C++ instance' }
    $vs = $vsRows[0].installationPath
    $generator = switch (([version]$vsRows[0].installationVersion).Major) {
        17 { 'Visual Studio 17 2022' }
        18 { 'Visual Studio 18 2026' }
        19 { 'Visual Studio 19 2027' }
        default { throw 'Unsupported Visual Studio compiler version' }
    }
    $cmakeHelp = & cmake.exe --help | Out-String
    if ($LASTEXITCODE -ne 0 -or -not $cmakeHelp.Contains($generator)) { throw "CMake does not support installed generator $generator" }
    $toolsVersion = (Get-Content "$vs\VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt" -Raw).Trim()
    $dumpbin = Get-Item "$vs\VC\Tools\MSVC\$toolsVersion\bin\Hostx64\x64\dumpbin.exe"
    if (-not $dumpbin.Exists) { throw 'No matching default x64 dumpbin' }
    "Selected actual compiler: $generator $($vsRows[0].installationVersion), default MSVC $toolsVersion" | Write-Host
    foreach ($src in $components) {
        $archive = Join-Path $work ($src.name + '.tar.gz')
        Fetch "https://codeload.github.com/$($src.repo)/tar.gz/$($src.rev)" $archive $src.sha
        $dir = Join-Path $work $src.name
        New-Item -ItemType Directory $dir | Out-Null
        # These are official immutable byte-pinned archives, not user input.
        Run 'tar.exe' @('-xzf',$archive,'--strip-components=1','-C',$dir)
        Copy-Item (Join-Path $dir $src.license) (Join-Path $Stage "licenses\$($src.name).txt")
    }
    Copy-Item "$work\libpng\LICENSES\MIT.txt" "$Stage\licenses\libpng-MIT.txt"
    Copy-Item "$work\libpng\LICENSES\MIT-0.txt" "$Stage\licenses\libpng-MIT-0.txt"
    $common = @('-G',$generator,'-A','x64',"-DCMAKE_GENERATOR_INSTANCE=$vs","-DCMAKE_INSTALL_PREFIX=$prefix", "-DCMAKE_PREFIX_PATH=$prefix", '-DBUILD_SHARED_LIBS=OFF','-DCMAKE_POLICY_DEFAULT_CMP0091=NEW','-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded','-DCMAKE_SYSTEM_VERSION=10.0','-DCMAKE_C_FLAGS=/D_WIN32_WINNT=0x0A00','-DCMAKE_CXX_FLAGS=/D_WIN32_WINNT=0x0A00','-DCMAKE_FIND_USE_PACKAGE_REGISTRY=OFF','-DCMAKE_FIND_USE_SYSTEM_PACKAGE_REGISTRY=OFF')
    function Configure([string]$name,[string[]]$extra) {
        Run 'cmake.exe' (@('-S',"$work\$name",'-B',"$work\build-$name") + $common + $extra)
    }
    function Install([string]$name) { Run 'cmake.exe' @('--build',"$work\build-$name",'--config','Release','--parallel','2','--target','install') }
    Configure 'zlib' @('-DZLIB_BUILD_SHARED=OFF','-DZLIB_BUILD_STATIC=ON','-DZLIB_BUILD_TESTING=OFF')
    Install 'zlib'
    $zlib = @(Get-ChildItem "$prefix\lib" -Filter 'libz*.lib')
    if ($zlib.Count -ne 1) { throw 'Expected precisely one built static zlib library' }
    $z = @("-DZLIB_LIBRARY=$($zlib[0].FullName)","-DZLIB_INCLUDE_DIR=$prefix\include", "-DZLIB_ROOT=$prefix",'-DZLIB_USE_STATIC_LIBS=ON')
    Configure 'libpng' ($z + @('-DPNG_SHARED=OFF','-DPNG_STATIC=ON','-DPNG_TESTS=OFF','-DPNG_TOOLS=OFF','-DPNG_EXECUTABLES=OFF','-DPNG_HARDWARE_OPTIMIZATIONS=OFF'))
    Install 'libpng'
    $png = @(Get-ChildItem "$prefix\lib" -Filter '*png*.lib')
    if ($png.Count -ne 1) { throw 'Expected precisely one built static libpng library' }
    Configure 'leptonica' ($z + @("-DPNG_LIBRARY=$($png[0].FullName)","-DPNG_PNG_INCLUDE_DIR=$prefix\include",'-DBUILD_PROG=OFF','-DSW_BUILD=OFF','-DSTRICT_CONF=ON','-DENABLE_ZLIB=ON','-DENABLE_PNG=ON','-DENABLE_GIF=OFF','-DENABLE_JPEG=OFF','-DENABLE_TIFF=OFF','-DENABLE_WEBP=OFF','-DENABLE_OPENJPEG=OFF'))
    Install 'leptonica'
    Configure 'tesseract' @('-DOPENMP_BUILD=OFF','-DGRAPHICS_DISABLED=ON','-DDISABLED_LEGACY_ENGINE=ON','-DENABLE_NATIVE=OFF','-DENABLE_LTO=OFF','-DBUILD_TRAINING_TOOLS=OFF','-DBUILD_TESTS=OFF','-DDISABLE_TIFF=ON','-DDISABLE_ARCHIVE=ON','-DDISABLE_CURL=ON','-DWIN32_MT_BUILD=ON','-DENABLE_CCACHE=OFF','-DINSTALL_CONFIGS=OFF',"-DLeptonica_DIR=$prefix\lib\cmake\leptonica")
    Run 'cmake.exe' @('--build',"$work\build-tesseract",'--config','Release','--parallel','2','--target','tesseract')
    $exe = @(Get-ChildItem "$work\build-tesseract" -Recurse -File -Filter 'tesseract.exe')
    if ($exe.Count -ne 1 -or $exe[0].Length -gt 20MB) { throw 'Missing or oversized source-built OCR executable' }
    Copy-Item $exe[0].FullName "$Stage\tesseract.exe"
    $models = 'https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/65727574dfcd264acbb0c3e07860e4e9e9b22185'
    Fetch "$models/ind.traineddata" "$Stage\tessdata\ind.traineddata" '69786901da87ab8766c1ea7fbb10b28f2110c14da3f6c8f2735df131fba95d88'
    Fetch "$models/eng.traineddata" "$Stage\tessdata\eng.traineddata" '7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2'
    Fetch "$models/LICENSE" "$Stage\licenses\tessdata-fast.txt" 'cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30'
    # Verify actual PE imports. No third-party DLL, CRT redistributable, sockets or TLS.
    $headers = & $dumpbin.FullName /HEADERS "$Stage\tesseract.exe" | Out-String
    if ($LASTEXITCODE -ne 0 -or $headers -notmatch '8664 machine \(x64\)') { throw 'OCR executable is not a verified PE x64 build' }
    $imports = & $dumpbin.FullName /DEPENDENTS "$Stage\tesseract.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Cannot inspect OCR dependencies' }
    $dlls = @($imports | ForEach-Object { if ($_ -match '^\s+([\w.-]+\.dll)\s*$') { $Matches[1].ToUpperInvariant() } })
    $allowed = @('KERNEL32.DLL','ADVAPI32.DLL','USER32.DLL','SHELL32.DLL','OLE32.DLL','OLEAUT32.DLL','GDI32.DLL','BCRYPT.DLL','CRYPT32.DLL','VERSION.DLL','PSAPI.DLL','SHLWAPI.DLL','NTDLL.DLL')
    if (-not $dlls.Count -or @($dlls | Where-Object { $_ -notin $allowed }).Count) { throw "Unexpected OCR imports: $($dlls -join ', ')" }
    # Version and enabled codecs are checked on the actual executable.
    $version = & "$Stage\tesseract.exe" --version 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0 -or $version -notmatch 'tesseract v?5\.5\.6' -or $version -notmatch 'leptonica[- ]1\.87\.0' -or $version -notmatch 'libpng 1\.6\.59' -or $version -notmatch 'zlib 1\.4' -or $version -match 'libcurl|libarchive|libjpeg|libtiff|libwebp|libopenjp2|OpenMP') { throw "Unexpected local OCR build: $version" }
    $compiler = Join-Path $dumpbin.Directory.FullName 'cl.exe'
    $toolchain = @{cmake=((& cmake.exe --version) -join "`n"); compiler=(Get-Item $compiler).VersionInfo.FileVersion; windowsSdkTarget='10.0'; generator="$generator x64"; visualStudio=$vsRows[0].installationVersion; msvcToolset=$toolsVersion; runnerImage=$env:ImageOS; runnerVersion=$env:ImageVersion; runtime='static MultiThreaded'}
    $source = @{schema=1; toolchain=$toolchain; components=$components; trainingData=@{repo='tesseract-ocr/tessdata_fast'; rev='65727574dfcd264acbb0c3e07860e4e9e9b22185'; version='4.1.0'}; imports=$dlls; versionOutput=$version}
    $source | ConvertTo-Json -Depth 6 | Set-Content "$Stage\source.json" -Encoding utf8NoBOM
    $files = @(Get-ChildItem $Stage -Recurse -File | Sort-Object FullName | ForEach-Object { [pscustomobject]@{path=$_.FullName.Substring($Stage.Length+1).Replace('\','/'); bytes=$_.Length; sha256=(Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()} })
    if (($files | Measure-Object -Property bytes -Sum).Sum -gt 30MB) { throw 'OCR bundle exceeds 30 MiB' }
    @{schema=1; files=$files} | ConvertTo-Json -Depth 5 | Set-Content "$Stage\manifest.json" -Encoding utf8NoBOM
    $digest = (Get-FileHash "$Stage\manifest.json" -Algorithm SHA256).Hash.ToLowerInvariant()
    "VESTRA_OCR_MANIFEST_SHA256=$digest" | Add-Content $env:GITHUB_ENV
    "Built pinned OCR from sources: $version. Imports: $($dlls -join ', '). Bundle bytes: $(($files | Measure-Object -Property bytes -Sum).Sum). Manifest SHA256: $digest" | Tee-Object -FilePath $env:GITHUB_STEP_SUMMARY -Append
} finally {
    # Unique build scratch path, never an existing/user workspace.
    Remove-Item $work -Recurse -Force
}

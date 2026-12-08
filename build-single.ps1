# Builds larp from source and packs it, with everything it loads, into dist\Larp.exe.
#   powershell -ExecutionPolicy Bypass -File build-single.ps1 [-SkipCargo]
# -Source   the larp source tree
# -Package  a larp package whose bin\ holds the third-party libraries
param(
    [string]$Source = (Join-Path $PSScriptRoot 'source'),
    [string]$Package = 'C:\Users\davie\Downloads\larp',
    [switch]$SkipCargo,
    # Menu and popup sounds (*.wav) played from sounds\ beside larp.exe
    [string]$Sounds = 'E:\GTA6\larp\bin\sounds',
    [ValidatePattern('^[A-Za-z0-9][A-Za-z0-9_-]*$')]
    [string]$OutputName = 'Larp-NVIDIA',
    [switch]$Diagnostics,
    [switch]$Native30,
    [switch]$Station
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$stage = if ($OutputName -eq 'Larp') { Join-Path $here 'stage' } else { Join-Path $here "stage-$OutputName" }
$dist = Join-Path $here 'dist'
$bin = Join-Path $stage 'bin'

if (-not $SkipCargo) {
    Push-Location $Source
    try {
        # cargo writes progress to stderr, which is not a failure
        $ErrorActionPreference = 'Continue'
        $cargoArgs = @('build', '--locked', '--release', '-p', 'larp')
        if ($Diagnostics) { $cargoArgs += @('--features', 'diagnostics') }
        cargo @cargoArgs 2>&1 | ForEach-Object { "$_" } | Select-Object -Last 4
        $code = $LASTEXITCODE
        $ErrorActionPreference = 'Stop'
        if ($code -ne 0) { throw "cargo build failed ($code)" }
    } finally { Pop-Location }
}

if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $bin, $dist | Out-Null

function Add-File($from, $to) {
    if (-not (Test-Path -LiteralPath $from)) { throw "missing: $from" }
    $target = Join-Path $bin $to
    New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
    Copy-Item -LiteralPath $from $target
}

# Third-party libraries: only copies that carry a valid signature of their maker
function Add-Signed($from, $to, $maker) {
    $s = Get-AuthenticodeSignature -LiteralPath $from
    if ($s.Status -ne 'Valid' -or $s.SignerCertificate.Subject -notmatch $maker) {
        throw "not a valid $maker signature: $from ($($s.Status))"
    }
    Add-File $from $to
}

# The program and the replacement shaders this source compiled
Add-File "$Source\target\release\larp.exe" 'larp.exe'
$shaderRoot = (Resolve-Path "$Source\target\shader-replace").Path
$shaders = Get-ChildItem $shaderRoot -Recurse -File | Where-Object { $_.Extension -in '.dxil', '.views', '.interface' }
if (-not $shaders) { throw "no compiled replacement shaders in $Source\target\shader-replace" }
foreach ($f in $shaders) {
    $relative = $f.FullName.Substring($shaderRoot.Length + 1)
    Add-File $f.FullName "shader-replace\$relative"
}

$p = "$Package\bin"
foreach ($n in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') { Add-Signed "$p\$n" $n 'Microsoft' }
foreach ($n in 'D3D12Core.dll', 'd3d12SDKLayers.dll') { Add-Signed "$p\D3D12\$n" "D3D12\$n" 'Microsoft' }
foreach ($n in 'amd_fidelityfx_loader_dx12.dll', 'amd_fidelityfx_upscaler_dx12.dll', 'amd_fidelityfx_framegeneration_dx12.dll') {
    Add-Signed "$p\fsr\$n" "fsr\$n" 'Advanced Micro Devices'
}
foreach ($n in 'libxess.dll', 'libxess_fg.dll', 'libxell.dll') { Add-Signed "$p\OptiScaler\$n" "xess\$n" 'Intel' }
if (Test-Path -LiteralPath "$p\dlss\nvngx_dlss.dll") {
    Add-Signed "$p\dlss\nvngx_dlss.dll" 'dlss\nvngx_dlss.dll' 'NVIDIA'
}

# Licences that travel with those files
Add-File "$Source\LICENSE" 'Licenses\larp_GPL-3.0.txt'
foreach ($f in Get-ChildItem "$p\Licenses" -File -ErrorAction SilentlyContinue) { Add-File $f.FullName "Licenses\$($f.Name)" }
foreach ($f in Get-ChildItem "$Source\crates" -Recurse -File -Filter '*OFL*' -ErrorAction SilentlyContinue) { Add-File $f.FullName "Licenses\$($f.Name)" }
Add-File "$Package\options.ini" 'options.default.ini'

# The Guide's and the achievement popup's sounds; without them both are silent
foreach ($dir in "$p\sounds", $Sounds) {
    if (Test-Path -LiteralPath $dir) {
        foreach ($f in Get-ChildItem -LiteralPath $dir -Filter '*.wav' -File) { Add-File $f.FullName "sounds\$($f.Name)" }
        break
    }
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = Join-Path $stage 'payload.zip'
$count = (Get-ChildItem $bin -Recurse -File).Count
# The archive's names start with bin\
$pack = Join-Path $stage 'pack'
New-Item -ItemType Directory $pack | Out-Null
Move-Item $bin (Join-Path $pack 'bin')
[IO.Compression.ZipFile]::CreateFromDirectory($pack, $zip, [IO.Compression.CompressionLevel]::Optimal, $false)
$id = Join-Path $stage 'payload.id'
(Get-FileHash $zip -Algorithm SHA256).Hash | Set-Content -Encoding ascii $id

$csc = 'C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$out = Join-Path $dist "$OutputName.exe"
$defines = @()
$extras = @()
if ($Native30) { $defines += '/define:LARP_NATIVE_30' }
if ($Station) {
    $defines += '/define:LARP_STATION'
    $catalog = Join-Path $stage 'station-settings.tsv'
    & (Join-Path $here 'station-catalog.ps1') -Source $Source -Output $catalog
    $extras += "/resource:$catalog,station-settings.tsv"
    $extras += (Join-Path $here 'launcher\Station.cs')
}
& $csc /nologo /target:winexe /optimize+ /platform:x64 `
    @defines `
    /reference:System.Windows.Forms.dll /reference:System.Drawing.dll /reference:System.IO.Compression.dll `
    "/resource:$zip,payload.zip" "/resource:$id,payload.id" "/out:$out" `
    @extras `
    (Join-Path $here 'LarpSingle.cs') (Join-Path $here 'launcher\Launcher.cs') (Join-Path $here 'launcher\Profiles.cs') (Join-Path $here 'launcher\Cpus.cs') (Join-Path $here 'launcher\Ram.cs')
if ($LASTEXITCODE -ne 0) { throw "csc failed ($LASTEXITCODE)" }

"packed $count files into $out ($([math]::Round((Get-Item $out).Length / 1MB)) MB)"

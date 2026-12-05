# One command for the runtimes this tree can still build:
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build-all.ps1
#
# It runs the shared menu contract (the parity test every runtime links), the
# launcher's build list test, builds Hydra from this tree and the two forks
# from their pinned upstreams through build-hybrids.ps1, stages the exes into
# the release folder, installs them into the launcher's runtime folders and
# rebuilds the zip. Foxhound is left out while its upstream source is gone; its
# installed build stays in the launcher and is never relabelled as current.
#
# Hydra is never modified. By default its shipped exe is kept unless the fresh
# build is byte-identical; `-UpdateHydra` takes the fresh build instead (for a
# release where Hydra's own source changed), `-SkipHydra` leaves it alone
# entirely.
param(
    [string]$Dist = "",
    [string]$Work = "",
    [string]$ReleaseDir = "",
    [string]$Runtime = "",
    [switch]$UpdateHydra,
    [switch]$SkipHydra,
    [switch]$SkipForks,
    [switch]$NoInstall
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$version = (Select-String -Path (Join-Path $root "crates/victory-mods/src/menu.rs") -Pattern 'pub const VERSION: &str = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw "could not read the menu version" }
$project = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
if (-not $Dist) { $Dist = Join-Path $project ".data/dist-all" }
elseif (-not [System.IO.Path]::IsPathRooted($Dist)) { $Dist = Join-Path $root $Dist }
if (-not $ReleaseDir) { $ReleaseDir = Join-Path $project ".data/release-$version" }
if (-not $Runtime) { $Runtime = Join-Path $env:LOCALAPPDATA "LeonidaBuns/runtime/builds" }
if (-not $Work) {
    $temp = $env:RUNNER_TEMP
    if (-not $temp) { $temp = $env:TEMP }
    $Work = Join-Path $temp "buns-hybrids"
}

$builds = @(
    @{ Name = "Hydra"; Asset = "Victory-Hydra.exe"; Folder = "hydra" },
    @{ Name = "NVIDIA"; Asset = "Victory-NVIDIA.exe"; Folder = "nvidia" },
    @{ Name = "Drumroll"; Asset = "Victory-Drumroll.exe"; Folder = "drumroll" },
    @{ Name = "Darner"; Asset = "Victory-Darner.exe"; Folder = "darner" },
    @{ Name = "Larp"; Asset = "Victory-Larp.zip"; Folder = "larp"; Package = $true }
)
if ($SkipForks) {
    $builds = @($builds | Where-Object { $_.Name -eq "Hydra" })
}

New-Item -ItemType Directory -Force $Dist | Out-Null
New-Item -ItemType Directory -Force $ReleaseDir | Out-Null

function Step([string]$Text) { Write-Host "== $Text" }

function Sha([string]$Path) {
    if (-not (Test-Path $Path)) { return "" }
    (Get-FileHash -Algorithm SHA256 -Path $Path).Hash.ToLowerInvariant()
}

Push-Location $root
try {
    # The shared contract: the same menu crate is linked into every runtime,
    # so one run of these tests is the parity check for all of them.
    Step "the shared menu contract (every runtime links it)"
    cargo test -p victory-mods parity
    if ($LASTEXITCODE -ne 0) { throw "the menu parity contract failed" }
    cargo test -p victory-mods kbm
    if ($LASTEXITCODE -ne 0) { throw "the shared input services failed" }

    Step "the launcher knows its six builds"
    cargo test -p leonida-launcher
    if ($LASTEXITCODE -ne 0) { throw "the launcher tests failed" }

    if (-not $SkipHydra) {
        Step "Hydra: cargo build --release --locked -p victory"
        cargo build --release --locked -p victory
        if ($LASTEXITCODE -ne 0) { throw "Hydra did not build" }
        Copy-Item (Join-Path $root "target/release/victory.exe") (Join-Path $Dist "Victory-Hydra.exe") -Force
    }
}
finally {
    Pop-Location
}

if (-not $SkipHydra) {
    $fresh = Sha (Join-Path $Dist "Victory-Hydra.exe")
    $shipped = Sha (Join-Path $ReleaseDir "Victory-Hydra.exe")
    if ($shipped -and $fresh -ne $shipped -and -not $UpdateHydra) {
        Write-Host "   Hydra's fresh build differs from the shipped one ($fresh vs $shipped)."
        Write-Host "   Keeping the shipped Hydra, as asked; pass -UpdateHydra to take the fresh build."
        Remove-Item (Join-Path $Dist "Victory-Hydra.exe") -Force
    }
}

if (-not $SkipForks) {
    Step "the two forks: build-hybrids.ps1 (clone, patch, test, build)"
    & (Join-Path $PSScriptRoot "build-hybrids.ps1") -Dist $Dist -Work $Work
    if ($LASTEXITCODE -ne 0) { throw "a fork did not build" }

    Step "Darner: build-darner.ps1 (clone, patch, build)"
    & (Join-Path $PSScriptRoot "build-darner.ps1") -Dist $Dist -Work (Join-Path $Work "darner")
    if ($LASTEXITCODE -ne 0) { throw "Darner did not build" }

    Step "Larp: build-larp.ps1 (clone, patch, build, package)"
    & (Join-Path $PSScriptRoot "build-larp.ps1") -Dist $Dist -Work (Join-Path $Work "larp") -Package
    if ($LASTEXITCODE -ne 0) { throw "Larp did not build" }
}
else {
    Step "the forks, Darner and Larp: skipped, staging what is in $Dist"
}

foreach ($build in $builds) {
    $from = Join-Path $Dist $build.Asset
    if (-not (Test-Path $from)) {
        if ($build.Name -eq "Hydra") { continue }
        throw "$($build.Name): $from is missing"
    }
    Copy-Item $from (Join-Path $ReleaseDir $build.Asset) -Force
    if ($build.Package) {
        Write-Host "   staged $($build.Asset); the launcher installs its complete package"
        continue
    }
    if (-not $NoInstall) {
        $folder = Join-Path $Runtime $build.Folder
        New-Item -ItemType Directory -Force $folder | Out-Null
        $exeName = if ($build.Name -eq "Darner") { "darner.exe" } else { "victory.exe" }
        Copy-Item $from (Join-Path $folder $exeName) -Force
    }
    Write-Host "   staged $($build.Asset) and $(if ($NoInstall) { 'not installed' } else { "installed to builds/$($build.Folder)" })"
}

Step "the release zip"
    $zip = Join-Path $ReleaseDir "Buns-Menu-v$version.zip"
$names = @("BunsMod.exe", "D3D12Core.dll", "Victory-Hydra.exe")
if (-not $SkipForks) {
    $names += @("Victory-NVIDIA.exe", "Victory-Drumroll.exe", "Victory-Darner.exe", "Victory-Larp.zip")
}
if (Test-Path (Join-Path $ReleaseDir "D3D12-LICENSE.txt")) {
    $names += "D3D12-LICENSE.txt"
}
$missing = $names | Where-Object { -not (Test-Path (Join-Path $ReleaseDir $_)) }
if ($missing) { throw "missing from the release folder: $($missing -join ', ')" }
Add-Type -AssemblyName System.IO.Compression.FileSystem
if (Test-Path $zip) { Remove-Item $zip -Force }
$archive = [System.IO.Compression.ZipFile]::Open($zip, "Create")
try {
    foreach ($name in $names) {
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $archive, (Join-Path $ReleaseDir $name), $name,
            [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
    }
}
finally { $archive.Dispose() }
$fresh = $names | ForEach-Object { (Get-Item (Join-Path $ReleaseDir $_)).LastWriteTimeUtc } | Sort-Object -Descending | Select-Object -First 1
if ((Get-Item $zip).LastWriteTimeUtc -lt $fresh) { throw "the zip is older than the runtimes it should carry" }
Write-Host ("   zip {0} bytes" -f (Get-Item $zip).Length)

Step "what shipped"
$shipped = @("Victory-Hydra.exe")
if (-not $SkipForks) {
    $shipped += @("Victory-NVIDIA.exe", "Victory-Drumroll.exe", "Victory-Darner.exe", "Victory-Larp.zip")
}
$shipped += @("BunsMod.exe", "Buns-Menu-v$version.zip")
foreach ($name in $shipped) {
    $path = Join-Path $ReleaseDir $name
    if (Test-Path $path) {
        Write-Host ("   {0}  {1}" -f (Sha $path), $name)
    }
}
if (-not $NoInstall) {
    foreach ($build in $builds) {
        $path = Join-Path (Join-Path $Runtime $build.Folder) "victory.exe"
        Write-Host ("   installed {0}  {1}" -f (Sha $path), $build.Folder)
    }
}
Write-Host "Every build this tree can produce is staged from the same menu contract; Foxhound stays on its installed build."

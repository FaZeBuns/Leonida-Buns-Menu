param(
    [string]$Dist = "",
    [string]$Work = "",
    [switch]$Package,
    [string]$OfficialZip = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Dist) { $Dist = Join-Path $root "dist" }
elseif (-not [System.IO.Path]::IsPathRooted($Dist)) { $Dist = Join-Path $root $Dist }
if (-not $Work) {
    $temp = $env:RUNNER_TEMP
    if (-not $temp) { $temp = $env:TEMP }
    $Work = Join-Path $temp "buns-larp"
}
$sourceMods = Join-Path $root "crates/victory-mods"
$sourceOverlay = Join-Path $root "crates/buns-overlay"
$menuVersion = (Select-String -Path (Join-Path $sourceMods "src/menu.rs") -Pattern 'pub const VERSION: &str = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $menuVersion) { throw "could not read the menu version" }
$patch = Join-Path $root "scripts/hybrid-patches/Larp/buns.patch"
if (-not (Test-Path $sourceOverlay)) { throw "crates/buns-overlay is missing" }
if (-not (Test-Path $patch)) { throw "scripts/hybrid-patches/Larp/buns.patch is missing" }

New-Item -ItemType Directory -Force $Dist | Out-Null
New-Item -ItemType Directory -Force $Work | Out-Null

# Pinned to the revision tested with the Buns menu. Update deliberately.
# LarpCity moved off GitHub: code and releases live on its own server now.
$repo = "larpcity/larp"
$tag = "v1.3.0"
$commit = "f2d29fea48a920b608c2e750d25ebfe06e0288c2"
$sourceUrl = "https://git.larpcity.xyz/$repo"
# The official package that supplies the shader replacements, DLSS/FSR and
# D3D12 support beside our patched exe. This is LarpCity's current stable
# Windows NVIDIA release.
$officialVersion = "v1.3.0"
$officialAsset = "larp-v1.3.0-windows-FULL.zip"

function Write-Text([string]$Path, [string]$Text) {
    [IO.File]::WriteAllText($Path, $Text, (New-Object Text.UTF8Encoding($false)))
}

$dir = Join-Path $Work "Larp"
if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
Write-Host "== Larp: $sourceUrl @ $commit"
git clone --quiet --branch $tag --depth 1 "$sourceUrl.git" $dir
if ($LASTEXITCODE -ne 0) { throw "cloning $sourceUrl failed" }
$head = (git -C $dir rev-parse HEAD).Trim()
if ($head -ne $commit) { throw "$tag is $head, not the pinned $commit" }

# The same menu state/actions/hooks and the portable panel as the other
# builds; Larp's GPU crate is `larp-gpu` and it has no victory-core.
Remove-Item -Recurse -Force (Join-Path $dir "crates/victory-mods") -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force (Join-Path $dir "crates/buns-overlay") -ErrorAction SilentlyContinue
Copy-Item -Recurse $sourceMods (Join-Path $dir "crates/victory-mods")
Copy-Item -Recurse $sourceOverlay (Join-Path $dir "crates/buns-overlay")

$modsCargo = Join-Path $dir "crates/victory-mods/Cargo.toml"
$modsText = [IO.File]::ReadAllText($modsCargo)
if ($modsText.Contains("victory-core.workspace")) {
    Write-Text $modsCargo $modsText.Replace("victory-core.workspace = true`n", "").Replace("victory-core.workspace = true`r`n", "")
}

$overlayCargo = Join-Path $dir "crates/buns-overlay/Cargo.toml"
$cargoText = [IO.File]::ReadAllText($overlayCargo)
if (-not $cargoText.Contains("larp-gpu")) {
    $cargoText = $cargoText.Replace(
        'victory-gpu = { path = "../victory-gpu" }',
        'larp-gpu = { path = "../larp-gpu" }'
    )
    if (-not $cargoText.Contains("larp-gpu")) { throw "$overlayCargo has no victory-gpu dependency" }
    Write-Text $overlayCargo $cargoText
}
Get-ChildItem -Path (Join-Path $dir "crates/buns-overlay/src") -Recurse -Filter *.rs | ForEach-Object {
    $text = [IO.File]::ReadAllText($_.FullName)
    if ($text.Contains("victory_gpu::")) {
        $text = $text.Replace("victory_gpu::frames_begun()", "larp_gpu::frame::current()")
        Write-Text $_.FullName $text.Replace("victory_gpu::", "larp_gpu::")
    }
}

# Install the panel and script VM after the image is mapped, mute the title's
# input while the panel is open, tick mods on the present thread, and keep the
# panel window out of Larp's title-window lookup. Larp keeps its own native
# keyboard/mouse path, so the shared keyboard-to-pad sample is deliberately
# not merged here.
git -C $dir apply --whitespace=nowarn $patch
if ($LASTEXITCODE -ne 0) { throw "the Larp patch did not apply" }
$run = [IO.File]::ReadAllText((Join-Path $dir "apps/larp/src/run.rs"))
if (-not $run.Contains("buns_overlay::install_larp")) {
    throw "the Larp patch left run.rs without the Buns overlay"
}
if (-not (Test-Path (Join-Path $dir "apps/larp/Cargo.toml"))) {
    throw "the Larp workspace layout changed; update the pinned revision deliberately"
}

Push-Location $dir
try {
    cargo build --release -p larp
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed for larp" }
} finally {
    Pop-Location
}

$exe = Join-Path $dir "target/release/larp.exe"
if (-not (Test-Path $exe)) { throw "larp.exe was not built" }
Copy-Item $exe (Join-Path $Dist "Victory-Larp.exe") -Force
Write-Host "built $(Join-Path $Dist 'Victory-Larp.exe')"

if (-not $Package) { return }

# The package is the official Larp runtime folder with our patched exe in
# `bin`, so shader replacements, DLSS/FSR and D3D12 support all travel together.
$packageRoot = Join-Path $Work "larp-package"
if (Test-Path $packageRoot) { Remove-Item -Recurse -Force $packageRoot }
New-Item -ItemType Directory -Force $packageRoot | Out-Null
$zip = $OfficialZip
if (-not $zip) {
    $zip = Join-Path $Work $officialAsset
    if (-not (Test-Path $zip)) {
        $url = "$sourceUrl/releases/download/$officialVersion/$officialAsset"
        Write-Host "== Larp package: $url"
        & curl.exe -fL --retry 3 --output $zip $url
        if ($LASTEXITCODE -ne 0) { throw "downloading the official Larp package failed" }
    }
}
if (-not (Test-Path $zip)) { throw "official Larp package not found at $zip" }
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Compression.ZipFile]::ExtractToDirectory($zip, $packageRoot)
$larpRoot = Join-Path $packageRoot "Larp"
foreach ($required in @(
    "bin/shader-replace",
    "bin/dlss",
    "bin/fsr",
    "bin/D3D12/D3D12Core.dll",
    "options.ini"
)) {
    if (-not (Test-Path (Join-Path $larpRoot $required))) {
        throw "the official Larp package has no $required"
    }
}
Copy-Item $exe (Join-Path $larpRoot "bin/larp.exe") -Force
$readme = @"
Buns Menu build for Larp
========================
Menu version: $menuVersion
Larp source:  $sourceUrl @ $commit ($tag)
Official runtime package: $officialVersion ($officialAsset) from git.larpcity.xyz

LarpCity's old GitHub copy is no longer updated. Code and releases come only
from git.larpcity.xyz.
v1.3.0 changed the shader cache key. The first start after this update
translates every shader again and builds the pipelines once: LarpCity reports
10-30 minutes, longer on older CPUs. Later starts reuse the cache, and later
Larp updates re-translate only the shaders they change.
BUILD.txt and the shader hashes in this folder describe LarpCity's official
package; bin/larp.exe here is the Buns-menu rebuild, so its hash differs.

The Buns panel opens with F8 (LB + RB on a pad); F1 stays Larp's. F5, F6 and F12 are the
shared world hotkeys (god mode, no-clip, waypoint teleport); F5 also hands input back to
the game while the panel is open. Larp's own F10 settings tree and the rest of its F-row
are unchanged. Saves live in the one shared %LOCALAPPDATA%\darner\data\7952987A
folder the Buns launcher gives every build; an older Larp data\7952987A profile is
merged into it once.
The launcher starts this package with Larp's native auto keyboard/gamepad path and its
own shader replacements; do not launch this exe without the rest of this folder.
"@
Write-Text (Join-Path $larpRoot "BUNS-MENU.txt") $readme

$packageZip = Join-Path $Dist "Victory-Larp.zip"
if (Test-Path $packageZip) { Remove-Item -Force $packageZip }
# Write standard forward-slash entry names. .NET's CreateFromDirectory uses
# backslashes on Windows, which other zip readers do not treat as folders.
$archive = [IO.Compression.ZipFile]::Open($packageZip, [IO.Compression.ZipArchiveMode]::Create)
try {
    Get-ChildItem -Path $larpRoot -Recurse -File | ForEach-Object {
        $relative = $_.FullName.Substring($larpRoot.Length + 1).Replace('\', '/')
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $archive,
            $_.FullName,
            $relative,
            [IO.Compression.CompressionLevel]::Optimal
        ) | Out-Null
    }
} finally {
    $archive.Dispose()
}
Write-Host "packed $(Join-Path $Dist 'Victory-Larp.zip')"

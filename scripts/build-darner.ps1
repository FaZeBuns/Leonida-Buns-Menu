param(
    [string]$Dist = "",
    [string]$Work = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Dist) { $Dist = Join-Path $root "dist" }
elseif (-not [System.IO.Path]::IsPathRooted($Dist)) { $Dist = Join-Path $root $Dist }
if (-not $Work) {
    $temp = $env:RUNNER_TEMP
    if (-not $temp) { $temp = $env:TEMP }
    $Work = Join-Path $temp "buns-darner"
}
$sourceMods = Join-Path $root "crates/victory-mods"
$sourceOverlay = Join-Path $root "crates/buns-overlay"
$patch = Join-Path $root "scripts/hybrid-patches/Darner/buns.patch"
if (-not (Test-Path $sourceOverlay)) { throw "crates/buns-overlay is missing" }
if (-not (Test-Path $patch)) { throw "scripts/hybrid-patches/Darner/buns.patch is missing" }

New-Item -ItemType Directory -Force $Dist | Out-Null
New-Item -ItemType Directory -Force $Work | Out-Null

# Pinned to the revision tested with the Buns menu. Update deliberately.
$repo = "tyr0nsur/Darner"
$commit = "e3dc83a1d3b8fd16de2302d496d4cb11b25bc38f"

function Write-Text([string]$Path, [string]$Text) {
    [IO.File]::WriteAllText($Path, $Text, (New-Object Text.UTF8Encoding($false)))
}

$dir = Join-Path $Work "Darner"
if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
$vendored = Join-Path $root "vendor/Darner"
if (Test-Path $vendored) {
    Write-Host "== Darner: vendored source at $vendored"
    Copy-Item -Recurse $vendored $dir
} else {
    Write-Host "== Darner: $repo @ $commit"
    git clone --quiet "https://github.com/$repo.git" $dir
    git -C $dir fetch --quiet --depth 1 origin $commit
    git -C $dir checkout --quiet --detach $commit
}

# The same menu state/actions/hooks and the portable panel as the Victory
# builds; only the GPU crate these honour is Darner's.
Remove-Item -Recurse -Force (Join-Path $dir "crates/victory-mods") -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force (Join-Path $dir "crates/buns-overlay") -ErrorAction SilentlyContinue
Copy-Item -Recurse $sourceMods (Join-Path $dir "crates/victory-mods")
Copy-Item -Recurse $sourceOverlay (Join-Path $dir "crates/buns-overlay")

$modsCargo = Join-Path $dir "crates/victory-mods/Cargo.toml"
$modsText = [IO.File]::ReadAllText($modsCargo)
if ($modsText.Contains("victory-core.workspace")) {
    # Darner's workspace has no victory-core; the shared code does not use it.
    Write-Text $modsCargo $modsText.Replace("victory-core.workspace = true`n", "").Replace("victory-core.workspace = true`r`n", "")
}

$overlayCargo = Join-Path $dir "crates/buns-overlay/Cargo.toml"
$cargoText = [IO.File]::ReadAllText($overlayCargo)
if (-not $cargoText.Contains("darner-gpu")) {
    $cargoText = $cargoText.Replace(
        'victory-gpu = { path = "../victory-gpu" }',
        'darner-gpu = { path = "../darner-gpu" }'
    )
    if (-not $cargoText.Contains("darner-gpu")) { throw "$overlayCargo has no victory-gpu dependency" }
    Write-Text $overlayCargo $cargoText
}
Get-ChildItem -Path (Join-Path $dir "crates/buns-overlay/src") -Recurse -Filter *.rs | ForEach-Object {
    $text = [IO.File]::ReadAllText($_.FullName)
    if ($text.Contains("victory_gpu::")) {
        Write-Text $_.FullName $text.Replace("victory_gpu::", "darner_gpu::")
    }
}

# Install the Buns panel after the image is mapped; mute the title's pad and
# keyboard while the panel is open; tap A/Enter only during the first ten
# seconds so the title's account picker starts and then stops.
git -C $dir apply --whitespace=nowarn $patch
if ($LASTEXITCODE -ne 0) { throw "the Darner patch did not apply" }
if (-not ([IO.File]::ReadAllText((Join-Path $dir "apps/darner/src/run.rs"))).Contains("buns_overlay::install_darner")) {
    throw "the Darner patch left run.rs without the Buns overlay"
}
if (-not ([IO.File]::ReadAllText((Join-Path $dir "crates/darner-hle/src/modules/gameinput.rs"))).Contains("auto_a_active")) {
    throw "the Darner patch left gameinput without the account picker"
}

Push-Location $dir
try {
    cargo build --release -p darner
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit $LASTEXITCODE" }
} finally {
    Pop-Location
}

$exe = Join-Path $dir "target/release/darner.exe"
if (-not (Test-Path $exe)) { throw "missing $exe" }
$out = Join-Path $Dist "Victory-Darner.exe"
Copy-Item $exe $out -Force
Write-Host "== wrote $out ($((Get-Item $out).Length) bytes)"

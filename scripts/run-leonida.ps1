# Leonida Buns Menu - launcher.
#
# Uses the game folder saved by setup-leonida.ps1, or asks for it once. Builds
# the runtime if it is missing, stages the required D3D12Core.dll, then hands
# off to the existing VIctory-Hydra play preset.

param(
    [string]$GameDir = '',
    [switch]$FourGB
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$configPath = Join-Path $root 'victory.toml'
$gameExe = 'game_scarlett_master.exe'

function Resolve-GameFolder {
    param([string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path)) { return $null }
    $candidate = $Path.Trim()
    if ($candidate.Length -ge 2) {
        $first = $candidate.Substring(0, 1)
        $last = $candidate.Substring($candidate.Length - 1, 1)
        if (($first -eq '"' -and $last -eq '"') -or ($first -eq "'" -and $last -eq "'")) {
            $candidate = $candidate.Substring(1, $candidate.Length - 2).Trim()
        }
    }
    try {
        $full = (Resolve-Path -LiteralPath $candidate -ErrorAction Stop).Path
    } catch {
        return $null
    }
    if (Test-Path -LiteralPath (Join-Path $full $gameExe) -PathType Leaf) { return $full }
    return $null
}

function Find-GameFolder {
    param([string]$Explicit)
    $candidates = New-Object System.Collections.Generic.List[string]
    if ($Explicit) { $candidates.Add($Explicit) }
    if ($env:VICTORY_GAME_DIR) { $candidates.Add($env:VICTORY_GAME_DIR) }
    if (Test-Path -LiteralPath $configPath) {
        $line = Select-String -LiteralPath $configPath -Pattern '^\s*game_dir\s*=\s*[''"](.+?)[''"]\s*$' | Select-Object -First 1
        if ($line) {
            $value = $line.Matches[0].Groups[1].Value.Replace('\\', '\').Replace('\"', '"')
            $candidates.Add($value)
        }
    }
    $candidates.Add((Join-Path (Split-Path $root -Parent) 'Game'))
    foreach ($candidate in $candidates) {
        $found = Resolve-GameFolder $candidate
        if ($found) { return $found }
    }
    return $null
}

$folder = Find-GameFolder $GameDir
if (-not $folder) {
    Write-Host "No game folder is configured yet; running setup first." -ForegroundColor Cyan
    & (Join-Path $PSScriptRoot 'setup-leonida.ps1')
    exit $LASTEXITCODE
}

$env:VICTORY_GAME_DIR = $folder

$runner = Join-Path $root 'target\release\victory.exe'
if (-not (Test-Path -LiteralPath $runner)) {
    Write-Host "The runtime is not built yet; building it now..."
    Push-Location $root
    try {
        & cargo build --release --locked -p victory
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed (exit $LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
}
if (-not (Test-Path -LiteralPath $runner)) {
    throw "No runtime at $runner. Run Setup-Leonida-Buns-Menu.cmd first."
}

$runnerDir = Split-Path $runner -Parent
$d3d12 = Join-Path $runnerDir 'D3D12\D3D12Core.dll'
if (-not (Test-Path -LiteralPath $d3d12)) {
    $source = Join-Path $root 'D3D12\D3D12Core.dll'
    if (Test-Path -LiteralPath $source) {
        New-Item -ItemType Directory -Force (Split-Path $d3d12 -Parent) | Out-Null
        Copy-Item -LiteralPath $source -Destination $d3d12 -Force
    } else {
        throw "DirectX 12 Agility SDK is missing. Run Setup-Leonida-Buns-Menu.cmd or Get-Agility-SDK.cmd first."
    }
}

$launcher = if ($FourGB) { 'Play-VIctory-4GB.cmd' } else { 'Play-VIctory.cmd' }
Write-Host "Launching with $folder"
Push-Location $root
try {
    & (Join-Path $root $launcher)
    exit $LASTEXITCODE
} finally {
    Pop-Location
}

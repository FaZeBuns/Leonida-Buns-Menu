param(
    [string]$Dist = "",
    [string]$Work = "",
    [string]$Only = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Dist) { $Dist = Join-Path $root "dist" }
elseif (-not [System.IO.Path]::IsPathRooted($Dist)) { $Dist = Join-Path $root $Dist }
if (-not $Work) {
    $temp = $env:RUNNER_TEMP
    if (-not $temp) { $temp = $env:TEMP }
    $Work = Join-Path $temp "buns-hybrids"
}
$sourceMods = Join-Path $root "crates/victory-mods"
$sourceOverlay = Join-Path $root "crates/buns-overlay"
if (-not (Test-Path $sourceOverlay)) { throw "crates/buns-overlay is missing" }

New-Item -ItemType Directory -Force $Dist | Out-Null
New-Item -ItemType Directory -Force $Work | Out-Null

# Pinned to the revisions tested with the Buns menu. Update deliberately.
# Foxhound's upstream (readmet3xt-lab/foxhound) was taken down in December
# 2026 — GitHub reports "Repository not found", so no release build can
# fetch it. It stays out of the matrix until its source is available again
# (vendored snapshot like NVIDIA's, or a restored upstream); its launcher
# keeps the installed build and retries later, so Foxhound players lose
# nothing. Its patches stay checked in under scripts/hybrid-patches.
$forks = @(
    @{ Name = "NVIDIA"; Repo = "trustno1-coder/VIctory-NVIDIA"; Commit = "f5c3d24346c16bc7f96b2ccca0ad8789e5ac6367"; Menu = "nvidia" },
    @{ Name = "Drumroll"; Repo = "liam-mcelhaney122/VIctory-Drumroll"; Commit = "b3e7d82db4073951f2394a30630b231f60c1486f"; Menu = "none" }
)

function Write-Text([string]$Path, [string]$Text) {
    [IO.File]::WriteAllText($Path, $Text, (New-Object Text.UTF8Encoding($false)))
}

function Replace-Once([string]$Path, [string]$Old, [string]$New) {
    $text = [IO.File]::ReadAllText($Path)
    if (-not $text.Contains($Old)) { throw "$Path does not contain the expected text" }
    Write-Text $Path $text.Replace($Old, $New)
}

foreach ($fork in ($forks | Where-Object { -not $Only -or $_.Name -eq $Only })) {
    $dir = Join-Path $Work $fork.Name
    if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
    $vendored = Join-Path $root "vendor/$($fork.Name)"
    if (Test-Path $vendored) {
        # NVIDIA's upstream was taken down in December 2026. Its tested source
        # snapshot lives in vendor/NVIDIA so a release build does not depend on
        # the unavailable repository.
        Write-Host "== $($fork.Name): vendored source at $vendored"
        Copy-Item -Recurse $vendored $dir
    } else {
        Write-Host "== $($fork.Name): $($fork.Repo) @ $($fork.Commit)"
        git clone --quiet "https://github.com/$($fork.Repo).git" $dir
        git -C $dir fetch --quiet --depth 1 origin $fork.Commit
        git -C $dir checkout --quiet --detach $fork.Commit
    }

    # The files that carry the tested fork-side fixes: the script VM install,
    # the auto-A default, the Hydra-style cursor lock and the patched pad/key
    # host. They are checked in under scripts/hybrid-patches so a release build
    # from a clean checkout has exactly the same runtime as the local build.
    $patchDir = Join-Path $root "scripts/hybrid-patches/$($fork.Name)"
    if (Test-Path $patchDir) {
        Get-ChildItem -Path $patchDir -Recurse -File | ForEach-Object {
            $relative = $_.FullName.Substring($patchDir.Length).TrimStart([char[]]@('\', '/'))
            $destination = Join-Path $dir $relative
            New-Item -ItemType Directory -Force (Split-Path -Parent $destination) | Out-Null
            Copy-Item $_.FullName $destination -Force
        }
    }

    # The same menu state/actions/hooks, and the portable panel, in every fork.
    Remove-Item -Recurse -Force (Join-Path $dir "crates/victory-mods") -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force (Join-Path $dir "crates/buns-overlay") -ErrorAction SilentlyContinue
    Copy-Item -Recurse $sourceMods (Join-Path $dir "crates/victory-mods")
    Copy-Item -Recurse $sourceOverlay (Join-Path $dir "crates/buns-overlay")

    $cargo = Join-Path $dir "apps/victory/Cargo.toml"
    $run = Join-Path $dir "apps/victory/src/run.rs"
    $hostRs = Join-Path $dir "crates/victory-gpu/src/host.rs"

    Replace-Once $cargo "walkdir.workspace = true" "walkdir.workspace = true`r`nvictory-mods = { path = `"../../crates/victory-mods`" }`r`nbuns-overlay = { path = `"../../crates/buns-overlay`" }"

    $runText = [IO.File]::ReadAllText($run)
    if (-not $runText.Contains("buns_overlay::install")) {
        Replace-Once $run "    victory_hle::runtime::set_main_image(image.base());" "    victory_hle::runtime::set_main_image(image.base());`r`n    buns_overlay::install(image.base());"
    }

    # Hydra's runtime takes the pad and keyboard for its panel inside its own
    # victory-hle and feeds a GTA-style keyboard + mouse stand-in pad. A fork's
    # victory-hle has neither, so the shared `victory-mods::kbm` runs the same
    # table, smoothing and `~` lock, and the shared capture flag mutes the
    # title while the panel is up. The pad body is wrapped in a closure so its
    # early returns still work; the stand-in is merged over the result.
    $hleCargo = Join-Path $dir "crates/victory-hle/Cargo.toml"
    $hleInput = Join-Path $dir "crates/victory-hle/src/modules/gameinput.rs"
    $hleCargoText = [IO.File]::ReadAllText($hleCargo)
    if (-not $hleCargoText.Contains("victory-mods")) {
        Replace-Once $hleCargo "[dependencies]" "[dependencies]`r`nvictory-mods = { path = `"../victory-mods`" }"
    }
    $hleText = [IO.File]::ReadAllText($hleInput)
    if (-not $hleText.Contains("victory_mods::kbm::sample")) {
        $nl = if ($hleText.Contains("`r`n")) { "`r`n" } else { "`n" }
        $padMatch = [regex]::Match($hleText, '(?m)^        fn pad\(&mut self, slot: usize\) -> Option<PadState> \{\r?\n')
        if (-not $padMatch.Success) { throw "$hleInput has no Host pad" }
        $bodyAt = $padMatch.Index + $padMatch.Length
        $closeMatch = [regex]::Match($hleText.Substring($bodyAt), '(?m)^        \}\r?\n')
        if (-not $closeMatch.Success) { throw "$hleInput has no end for the Host pad" }
        $closeAt = $bodyAt + $closeMatch.Index
        $open = "            let host = (|| -> Option<PadState> {" + $nl
        $merge = @(
            "            })();",
            "            // The Buns menu reads XInput itself and takes the pad while its",
            "            // panel is open, as Hydra's runtime does; F5 hands it back.",
            "            if victory_mods::menu::captures_input() {",
            "                return Some(PadState::default());",
            "            }",
            "            // Hydra's GTA-style keyboard + mouse stand-in: keys press buttons",
            "            // and the left stick, the mouse drives the right stick, LMB/RMB",
            "            // are the triggers and MMB is RB.",
            "            let Some(extra) = victory_mods::kbm::sample(slot) else {",
            "                return host;",
            "            };",
            "            let mut pad = host.unwrap_or_default();",
            "            pad.buttons |= extra.buttons;",
            "            let further = |a: f32, b: f32| if b.abs() > a.abs() { b } else { a };",
            "            pad.left_trigger = further(pad.left_trigger, extra.left_trigger);",
            "            pad.right_trigger = further(pad.right_trigger, extra.right_trigger);",
            "            pad.left_x = further(pad.left_x, extra.left_x);",
            "            pad.left_y = further(pad.left_y, extra.left_y);",
            "            pad.right_x = further(pad.right_x, extra.right_x);",
            "            pad.right_y = further(pad.right_y, extra.right_y);",
            "            Some(pad)"
        ) -join $nl
        $hleText = $hleText.Insert($closeAt, $merge + $nl)
        $hleText = $hleText.Insert($bodyAt, $open)
        $implAt = $hleText.IndexOf("impl Source for Host {")
        $keysAt = $hleText.IndexOf("        fn keys(&mut self) -> Vec<KeyState> {", $implAt)
        if ($keysAt -lt 0) { throw "$hleInput has no Host keys" }
        $keysGuard = "            // The Buns menu owns the keyboard while its panel is up.$nl            if victory_mods::menu::captures_input() {$nl                return Vec::new();$nl            }$nl"
        $keysLine = $hleText.IndexOf("`n", $keysAt) + 1
        $hleText = $hleText.Insert($keysLine, $keysGuard)
        Write-Text $hleInput $hleText
    }

    # The fork's title_window() picks the first visible top-level window of the
    # process. Without this it can pick the Buns panel and draw the game in it.
    $hostText = [IO.File]::ReadAllText($hostRs)
    if (-not $hostText.Contains("BunsMenuOverlay")) {
        $pattern = '(?m)(if process == windows::Win32::System::Threading::GetCurrentProcessId\(\)\s*\r?\n\s*&& IsWindowVisible\(hwnd\)\.as_bool\(\)\s*\r?\n\s*\{)'
        $replacement = '$1' + "`r`n                // The Buns menu panel is ours, not the title's.`r`n                let mut class = [0u16; 64];`r`n                let len = GetClassNameW(hwnd, &mut class);`r`n                if len > 0 && String::from_utf16_lossy(&class[..len as usize]) == `"BunsMenuOverlay`" {`r`n                    return true.into();`r`n                }"
        $regex = New-Object Text.RegularExpressions.Regex($pattern)
        $replaced = $regex.Replace($hostText, $replacement, 1)
        if ($replaced -eq $hostText) { throw "$hostRs does not contain title_window's window loop" }
        Write-Text $hostRs $replaced
    }

    if ($fork.Menu -eq "nvidia") {
        $nvidiaHost = [IO.File]::ReadAllText($hostRs)
        if ($nvidiaHost.Contains("            p.menu.draw(self, copy, &back, (width, height), format);")) {
            Replace-Once $hostRs "            p.menu.draw(self, copy, &back, (width, height), format);" "            // VIctory-NVIDIA's F1 panel is replaced by the Buns menu overlay.`r`n            // p.menu.draw(self, copy, &back, (width, height), format);"
        }
        if ([IO.File]::ReadAllText($hostRs).Contains("            p.menu.frame();")) {
            Replace-Once $hostRs "            p.menu.frame();" "            // VIctory-NVIDIA's F1 panel is replaced by the Buns menu overlay.`r`n            // p.menu.frame();"
        }
    }

    # The FPS box reads `victory_mods::perf`; tick it once per presented frame,
    # as Hydra's renderer does from its own present.
    $gpuCargo = Join-Path $dir "crates/victory-gpu/Cargo.toml"
    $gpuCargoText = [IO.File]::ReadAllText($gpuCargo)
    if (-not $gpuCargoText.Contains("victory-mods")) {
        Replace-Once $gpuCargo "[dependencies]" "[dependencies]`r`nvictory-mods = { path = `"../victory-mods`" }"
    }
    $gpuRsText = [IO.File]::ReadAllText($hostRs)
    if (-not $gpuRsText.Contains("victory_mods::perf::tick()")) {
        $gnl = if ($gpuRsText.Contains("`r`n")) { "`r`n" } else { "`n" }
        $anchor = switch ($fork.Name) {
            "Foxhound" { "                crate::streamline::present_returned(called);" }
            "NVIDIA" { "                retry = Some(p.swap_chain.Present(0, DXGI_PRESENT(0)).0);" }
            default { "            let status = p.swap_chain.Present(0, DXGI_PRESENT(0));" }
        }
        $hits = ([regex]::Matches($gpuRsText, [regex]::Escape($anchor))).Count
        if ($hits -ne 1) { throw "$hostRs : the present anchor was found $hits times" }
        $indent = if ($fork.Name -eq "Drumroll") { "            " } else { "                " }
        Write-Text $hostRs ($gpuRsText.Replace($anchor, $anchor + $gnl + $indent + "victory_mods::perf::tick();"))
    }

    Push-Location $dir
    # The shared services: Hydra's keyboard/mouse stand-in and `~` lock, then
    # the input harness (scripted desktop + pad through the overlay's poll).
    cargo test -p victory-mods parity
    if ($LASTEXITCODE -ne 0) { Pop-Location; throw "$($fork.Name) menu parity failed" }
    cargo test -p victory-mods kbm
    if ($LASTEXITCODE -ne 0) { Pop-Location; throw "$($fork.Name) kbm tests failed" }
    cargo test -p buns-overlay
    if ($LASTEXITCODE -ne 0) { Pop-Location; throw "$($fork.Name) harness failed" }
    cargo build --release -p victory
    $code = $LASTEXITCODE
    Pop-Location
    if ($code -ne 0) { throw "$($fork.Name) did not build" }
    Copy-Item (Join-Path $dir "target/release/victory.exe") (Join-Path $Dist "Victory-$($fork.Name).exe") -Force
}

Write-Host "Hybrids staged in $Dist"

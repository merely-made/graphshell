#Requires -Version 7.4
# Copyright 2026 Mark Alan Boykin
# SPDX-License-Identifier: MPL-2.0
# Build `djinn.exe` as a development release on this Windows host: build-dev.sh
# for Windows (Graphshell long-runs D41, D45, D34). The commit, whether
# tracked files differ from it, and the version NEXT_PATCH-dev.YYYYMMDDHHMMSS
# from the commit's UTC committer time go to the build as DJINN_BUILD_*,
# which only the djinn binary reads. Extra arguments go to cargo. Symbols are
# stripped, keeping it well under Luggage's 128 MiB artifact limit. Prints the
# binary's path and its own account.

[CmdletBinding()]
param(
    [Parameter(ValueFromRemainingArguments)] [string[]] $CargoArguments = @()
)

$ErrorActionPreference = 'Stop'
function Invoke-Git { $out = & git @args; if ($LASTEXITCODE -ne 0) { throw "git $args failed." }; $out }
$repo = Invoke-Git -C $PSScriptRoot rev-parse --show-toplevel
$manifest = Join-Path $repo 'host/ports/mere-resident/Cargo.toml'
$line = Select-String -LiteralPath $manifest -Pattern '^version = "([0-9]+)\.([0-9]+)\.([0-9]+)"$' | Select-Object -First 1
if (!$line) { throw "$manifest has no plain MAJOR.MINOR.PATCH version." }
$part = $line.Matches[0].Groups
$next = "$($part[1].Value).$($part[2].Value).$([int]$part[3].Value + 1)"
$commit = Invoke-Git -C $repo rev-parse HEAD
$seconds = [long](Invoke-Git -C $repo show -s --format=%ct HEAD)
$stamp = [DateTimeOffset]::FromUnixTimeSeconds($seconds).UtcDateTime.ToString('yyyyMMddHHmmss')
$dirty = if (Invoke-Git -C $repo status --porcelain --untracked-files=no) { 'true' } else { 'false' }
$version = "$next-dev.$stamp"

$names = 'DJINN_BUILD_VERSION', 'DJINN_BUILD_COMMIT', 'DJINN_BUILD_DIRTY'
$env:DJINN_BUILD_VERSION = $version
$env:DJINN_BUILD_COMMIT = $commit
$env:DJINN_BUILD_DIRTY = if ($dirty -eq 'true') { '1' } else { '0' }
Push-Location (Join-Path $repo 'host')
try {
    & cargo build --release -p mere-resident --bin djinn --config 'profile.release.strip="symbols"' @CargoArguments
    if ($LASTEXITCODE -ne 0) { throw "cargo build exited with $LASTEXITCODE." }
} finally {
    Pop-Location
    foreach ($name in $names) { Remove-Item -LiteralPath "Env:$name" -ErrorAction SilentlyContinue }
}

$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repo 'host/target' }
$binary = Join-Path $target 'release/djinn.exe'
$expected = '{"version":"' + $version + '","commit":"' + $commit + '","dirty":' + $dirty + '}'
$reported = (& $binary --version) -join "`n"
if ($reported -cne $expected) { throw "The binary reports $reported, not $expected." }
(Resolve-Path -LiteralPath $binary).Path
$reported

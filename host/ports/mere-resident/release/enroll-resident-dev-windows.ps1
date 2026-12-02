#Requires -Version 7.4
# Copyright 2026 Mark Alan Boykin
# SPDX-License-Identifier: MPL-2.0
# List the installed resident's development product with this host's own
# Luggage receiver (Graphshell long-runs L5, D34, D38 to D40). Run once, as
# the Windows user whose `djinn-resident` task runs the resident, in a normal
# (not elevated) terminal. Nothing crosses a privilege boundary: the receiver,
# its policy and feed, and the upgrade adapter with its config and journal go
# under this user's %LOCALAPPDATA%\Merely\luggage, which only this user and
# SYSTEM may open, as the development key's folder is. The staged directory
# holds SHA256SUMS, luggage-ssh-update.exe, luggage-ssh-publish.exe,
# djinn-resident-upgrade.exe (built on this host), upgrade.json and
# djinn-resident-dev.json (its publisher key is the development key, D36).

[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $StagedDirectory,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{64}$')] [string] $ChecksumListSha256,
    [string] $Root = (Join-Path $env:LOCALAPPDATA 'Merely\luggage')
)

$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if ([Security.Principal.WindowsPrincipal]::new($identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this as the resident''s owner in a terminal that is not elevated.'
}
if (Test-Path -LiteralPath $Root) { throw "Review the existing installation at $Root." }
function Get-Sha256([string] $Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }

$product = 'djinn-resident-dev'
$products = Join-Path $Root 'products.d'
$feed = Join-Path $Root "$product\feed"
$adapterHome = Join-Path $Root 'djinn-resident-upgrade'
$adapter = Join-Path $adapterHome 'djinn-resident-upgrade.exe'
$files = 'luggage-ssh-update.exe', 'luggage-ssh-publish.exe', 'djinn-resident-upgrade.exe', 'upgrade.json', "$product.json"

$sums = Join-Path $StagedDirectory 'SHA256SUMS'
if ((Get-Sha256 $sums) -ne $ChecksumListSha256) { throw 'SHA256SUMS is not the list named on the command line.' }
$pinned = @{}
foreach ($line in Get-Content -LiteralPath $sums) {
    if ($line -notmatch '^([0-9a-f]{64})  ([A-Za-z0-9._-]+)$') { throw "Unexpected line in SHA256SUMS: $line" }
    $pinned[$Matches[2]] = $Matches[1]
}
foreach ($name in $files) {
    if (!$pinned.ContainsKey($name)) { throw "Missing pinned file $name." }
    if ((Get-Sha256 (Join-Path $StagedDirectory $name)) -ne $pinned[$name]) { throw "$name differs from SHA256SUMS." }
}
$policy = Get-Content -LiteralPath (Join-Path $StagedDirectory "$product.json") -Raw | ConvertFrom-Json
if ($policy.installer -ne $adapter) { throw 'The policy names another installer.' }
if ($policy.feed -ne $feed) { throw 'The policy names another feed.' }
$config = Get-Content -LiteralPath (Join-Path $StagedDirectory 'upgrade.json') -Raw | ConvertFrom-Json
if (!(Test-Path -LiteralPath $config.binary -PathType Leaf)) { throw "No resident binary at $($config.binary)." }
if ((Get-Sha256 $config.binary) -ne $config.baseline_sha256) {
    throw 'The installed resident is not the baseline named in upgrade.json.'
}
if (!(Get-ScheduledTask -TaskName $config.task -ErrorAction SilentlyContinue)) { throw "No task $($config.task)." }

try {
    # SYSTEM and this user only, nothing inherited, like the development key.
    $directory = New-Item -ItemType Directory -Path $Root
    $acl = Get-Acl -LiteralPath $directory.FullName
    $acl.SetAccessRuleProtection($true, $false)
    foreach ($rule in @($acl.Access)) { [void] $acl.RemoveAccessRule($rule) }
    $inherit = [Security.AccessControl.InheritanceFlags]'ContainerInherit, ObjectInherit'
    foreach ($who in 'NT AUTHORITY\SYSTEM', $identity.Name) {
        $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new(
            $who, 'FullControl', $inherit, 'None', 'Allow'))
    }
    Set-Acl -LiteralPath $directory.FullName -AclObject $acl
    foreach ($path in $products, $feed, (Join-Path $adapterHome 'state')) {
        New-Item -ItemType Directory -Path $path -Force | Out-Null
    }
    Copy-Item -LiteralPath (Join-Path $StagedDirectory 'luggage-ssh-update.exe') -Destination $Root
    Copy-Item -LiteralPath (Join-Path $StagedDirectory 'luggage-ssh-publish.exe') -Destination $Root
    Copy-Item -LiteralPath (Join-Path $StagedDirectory 'djinn-resident-upgrade.exe') -Destination $adapter
    Copy-Item -LiteralPath (Join-Path $StagedDirectory 'upgrade.json') -Destination $adapterHome
    Copy-Item -LiteralPath (Join-Path $StagedDirectory "$product.json") -Destination $products

    # The adapter reads the running resident: its task, status and the agent.
    $version = & $adapter running-version
    if ($LASTEXITCODE -ne 0) { throw "The adapter could not read the resident (exit $LASTEXITCODE)." }
} catch {
    if (Test-Path -LiteralPath $Root) { Remove-Item -LiteralPath $Root -Recurse -Force }
    throw
}
"Listed $product with this host's Luggage receiver at $Root; the resident reports $version."

#Requires -Version 7.4
# Copyright 2026 Mark Alan Boykin
# SPDX-License-Identifier: MPL-2.0
# Install a signed development release of the resident on this Windows host
# through its own Luggage receiver (Graphshell long-runs D34, D38): Mark runs
# this, as the resident's owner, not elevated. There is no SSH hop here: the
# product is named to the receiver as sshd names it (SSH_ORIGINAL_COMMAND),
# so the dispatcher's allowlist decides as it does on the Linux hosts. The
# receiver verifies and publishes the release into the protected feed, then
# installs it by the manifest digest through djinn-resident-upgrade.

[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $ReleaseDirectory,
    [ValidatePattern('^[a-z0-9][a-z0-9-]*$')] [string] $Product = 'djinn-resident-dev',
    [string] $Root = (Join-Path $env:LOCALAPPDATA 'Merely\luggage')
)

$ErrorActionPreference = 'Stop'
$receiver = Join-Path $Root 'luggage-ssh-update.exe'
$publisher = Join-Path $Root 'luggage-ssh-publish.exe'
$products = Join-Path $Root 'products.d'
$manifest = Join-Path $ReleaseDirectory 'luggage.json'
$artifact = Join-Path $ReleaseDirectory 'djinn.exe'
foreach ($path in $receiver, $publisher, $manifest, "$manifest.sig", $artifact) {
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing $path" }
}
$receive = @('--policies', $products, '--default', $Product)
$previous = $env:SSH_ORIGINAL_COMMAND
$env:SSH_ORIGINAL_COMMAND = $Product
try {
    $response = & $publisher $manifest $artifact | & $receiver @receive
    if ($LASTEXITCODE -ne 0) { throw "Publication exited with $LASTEXITCODE." }
    $publication = $response | ConvertFrom-Json
    if ($publication.status -ne 'published' -or $publication.manifest_blake3 -notmatch '^[a-f0-9]{64}$') {
        throw 'The receiver did not confirm publication.'
    }
    $response = $publication.manifest_blake3 | & $receiver @receive
    if ($LASTEXITCODE -ne 0) { throw "Installation exited with $LASTEXITCODE." }
    $installed = $response | ConvertFrom-Json
    if ($installed.status -ne 'installed' -or $installed.manifest_blake3 -ne $publication.manifest_blake3 -or
        $installed.version -ne $publication.version) {
        throw 'The installation receipt differs from the publication.'
    }
} finally {
    $env:SSH_ORIGINAL_COMMAND = $previous
}
[pscustomobject]@{
    Device = $env:COMPUTERNAME
    Product = $Product
    Version = $installed.version
    ManifestBlake3 = $installed.manifest_blake3
    Status = $installed.status
}

#Requires -Version 7.4
# Copyright 2026 Mark Alan Boykin
# SPDX-License-Identifier: MPL-2.0
# Make a signed development release of the resident (Graphshell long-runs D4,
# D36, D41) from a binary its host built with build-dev.sh: the artifact and
# its signature, luggage.json naming the host's protected feed, and the
# manifest's signature, all by the development key on this machine.

[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Artifact,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+-dev\.[0-9]{14}$')] [string] $Version,
    [Parameter(Mandatory)] [string] $ReleaseDirectory,
    [ValidatePattern('^[a-z0-9][a-z0-9-]*$')] [string] $Target = 'djinn-resident-linux-x86_64',
    [ValidatePattern('^[a-z0-9][a-z0-9-]*$')] [string] $Product = 'djinn-resident-dev',
    [ValidatePattern('^/[A-Za-z0-9._/-]+$')] [string] $Feed = "/var/lib/luggage/$Product/feed",
    [string] $Manifester = (Get-Command luggage-manifest.exe -CommandType Application).Source
)

$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $ReleaseDirectory) { throw "$ReleaseDirectory exists; a release directory is made once." }
New-Item -ItemType Directory -Path $ReleaseDirectory | Out-Null
$artifactCopy = Join-Path $ReleaseDirectory 'djinn'
Copy-Item -LiteralPath $Artifact -Destination $artifactCopy
$sign = Join-Path $PSScriptRoot 'sign-djinn-dev-release.ps1'
& $sign -Path $artifactCopy | Out-Null
$manifest = Join-Path $ReleaseDirectory 'luggage.json'
& $Manifester --artifact $artifactCopy --version $Version --format external --target $Target `
    --signature "$artifactCopy.sig" --url "file://$Feed/djinn" --out $manifest
if ($LASTEXITCODE -ne 0) { throw "luggage-manifest exited with $LASTEXITCODE." }
& $sign -Path $manifest | Out-Null
[pscustomobject]@{
    ReleaseDirectory = (Resolve-Path -LiteralPath $ReleaseDirectory).Path
    Version = $Version
    Product = $Product
    ArtifactSha256 = (Get-FileHash -LiteralPath $artifactCopy -Algorithm SHA256).Hash.ToLowerInvariant()
    Bytes = (Get-Item -LiteralPath $artifactCopy).Length
}

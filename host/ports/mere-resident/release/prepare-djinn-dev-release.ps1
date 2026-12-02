#Requires -Version 7.4
# Copyright 2026 Mark Alan Boykin
# SPDX-License-Identifier: MPL-2.0
# Make a signed development release of the resident (Graphshell long-runs D4,
# D36, D41) from a binary its host built with build-dev.sh or build-dev.ps1:
# the artifact and its signature, luggage.json naming the host's protected
# feed, and the manifest's signature, all by the development key on this
# machine. A Windows feed (a drive path, D34) names `djinn.exe` and the
# Windows target.

[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Artifact,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+-dev\.[0-9]{14}$')] [string] $Version,
    [Parameter(Mandatory)] [string] $ReleaseDirectory,
    [ValidatePattern('^[a-z0-9][a-z0-9_-]*$')] [string] $Target = 'djinn-resident-linux-x86_64',
    [ValidatePattern('^[a-z0-9][a-z0-9-]*$')] [string] $Product = 'djinn-resident-dev',
    [ValidatePattern('^(/[A-Za-z0-9._/-]+|[A-Za-z]:\\[A-Za-z0-9._ \\-]+)$')] [string] $Feed = "/var/lib/luggage/$Product/feed",
    [string] $Manifester = (Get-Command luggage-manifest.exe -CommandType Application).Source
)

$ErrorActionPreference = 'Stop'
$windowsFeed = $Feed -match '^[A-Za-z]:'
if ($windowsFeed -and !$PSBoundParameters.ContainsKey('Target')) { $Target = 'djinn-resident-windows-x86_64' }
$name = if ($windowsFeed) { 'djinn.exe' } else { 'djinn' }
$url = if ($windowsFeed) { [Uri]::new((Join-Path $Feed $name)).AbsoluteUri } else { "file://$Feed/$name" }
if (Test-Path -LiteralPath $ReleaseDirectory) { throw "$ReleaseDirectory exists; a release directory is made once." }
New-Item -ItemType Directory -Path $ReleaseDirectory | Out-Null
$artifactCopy = Join-Path $ReleaseDirectory $name
Copy-Item -LiteralPath $Artifact -Destination $artifactCopy
$sign = Join-Path $PSScriptRoot 'sign-djinn-dev-release.ps1'
& $sign -Path $artifactCopy | Out-Null
$manifest = Join-Path $ReleaseDirectory 'luggage.json'
& $Manifester --artifact $artifactCopy --version $Version --format external --target $Target `
    --signature "$artifactCopy.sig" --url $url --out $manifest
if ($LASTEXITCODE -ne 0) { throw "luggage-manifest exited with $LASTEXITCODE." }
& $sign -Path $manifest | Out-Null
[pscustomobject]@{
    ReleaseDirectory = (Resolve-Path -LiteralPath $ReleaseDirectory).Path
    Version = $Version
    Product = $Product
    Target = $Target
    ArtifactSha256 = (Get-FileHash -LiteralPath $artifactCopy -Algorithm SHA256).Hash.ToLowerInvariant()
    Bytes = (Get-Item -LiteralPath $artifactCopy).Length
}

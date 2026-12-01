#Requires -Version 7.4
# Copyright 2026 Mark Alan Boykin
# SPDX-License-Identifier: MPL-2.0
# Run once on O-PC, in a local terminal, as the Windows user who signs Djinn
# development builds (long-runs D4, D36). It writes the development publisher
# key under %LOCALAPPDATA%\Merely\release-keys\djinn-dev with its passphrase
# DPAPI-protected for this user, as the fleet key's is, and prints only the
# public key. The fleet key is not read or changed.

[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$keyDirectory = Join-Path $env:LOCALAPPDATA 'Merely/release-keys/djinn-dev'
$key = Join-Path $keyDirectory 'publisher.key'
$unlockFile = Join-Path $keyDirectory 'unlock.dpapi'
if (Test-Path -LiteralPath $keyDirectory) {
    throw "$keyDirectory exists. Keep or remove it deliberately; this makes a new key only."
}
$packager = (Get-Command cargo-packager.exe -CommandType Application).Source

$first = Read-Host -AsSecureString 'Passphrase for the Djinn development publisher key'
$second = Read-Host -AsSecureString 'The same passphrase again'
$a = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($first)
$b = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($second)
try {
    $passphrase = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($a)
    if ($passphrase.Length -lt 12) { throw 'Use a passphrase of at least 12 characters.' }
    if ($passphrase -cne [Runtime.InteropServices.Marshal]::PtrToStringBSTR($b)) {
        throw 'The two passphrases differ.'
    }

    # SYSTEM and this user only, nothing inherited, like djinn-fleet.
    $directory = New-Item -ItemType Directory -Path $keyDirectory
    $acl = Get-Acl -LiteralPath $directory.FullName
    $acl.SetAccessRuleProtection($true, $false)
    foreach ($rule in @($acl.Access)) { [void] $acl.RemoveAccessRule($rule) }
    $inherit = [Security.AccessControl.InheritanceFlags]'ContainerInherit, ObjectInherit'
    foreach ($who in 'NT AUTHORITY\SYSTEM', [Security.Principal.WindowsIdentity]::GetCurrent().Name) {
        $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new(
            $who, 'FullControl', $inherit, 'None', 'Allow'))
    }
    Set-Acl -LiteralPath $directory.FullName -AclObject $acl

    $start = [Diagnostics.ProcessStartInfo]::new($packager)
    $start.UseShellExecute = $false
    $start.Environment['CARGO_PACKAGER_SIGN_PRIVATE_KEY_PASSWORD'] = $passphrase
    foreach ($argument in 'signer', 'generate', '--ci', '--path', $key) {
        $start.ArgumentList.Add($argument)
    }
    $process = [Diagnostics.Process]::Start($start)
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "cargo-packager could not make the key (exit $($process.ExitCode))." }
    $first | ConvertFrom-SecureString | Set-Content -LiteralPath $unlockFile -NoNewline
} catch {
    if (Test-Path -LiteralPath $keyDirectory) { Remove-Item -LiteralPath $keyDirectory -Recurse -Force }
    throw
} finally {
    if ($start) { [void] $start.Environment.Remove('CARGO_PACKAGER_SIGN_PRIVATE_KEY_PASSWORD') }
    $passphrase = $null
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($a)
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($b)
    $first.Dispose()
    $second.Dispose()
    if ($process) { $process.Dispose() }
}

foreach ($path in $key, "$key.pub", $unlockFile) {
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing $path after generation." }
}
# Prove the stored passphrase unlocks the key, through the signing script.
$probe = Join-Path $keyDirectory 'unlock-probe.txt'
Set-Content -LiteralPath $probe -Value 'djinn-dev unlock probe'
try {
    & (Join-Path $PSScriptRoot 'sign-djinn-dev-release.ps1') -Path $probe | Out-Null
} finally {
    Remove-Item -LiteralPath $probe, "$probe.sig" -ErrorAction SilentlyContinue
}
$public = (Get-Content -LiteralPath "$key.pub" -Raw).Trim()
[pscustomobject]@{
    PublicKeyFile = "$key.pub"
    PublicKeySha256 = (Get-FileHash -LiteralPath "$key.pub" -Algorithm SHA256).Hash.ToLowerInvariant()
    PublisherKey = $public
}

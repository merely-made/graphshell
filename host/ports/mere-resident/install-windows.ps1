[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [Alias("DeviceHostBinary")]
    [string]$DjinnBinary,
    [Parameter(Mandatory = $true)]
    [string]$NativeHostBinary,
    [string]$CustodianBinary,
    [string]$InstallRoot = (Join-Path $env:LOCALAPPDATA "Djinn\bin"),
    [string]$TaskName = "djinn-resident",
    [string]$LegacyTaskName = "graphshell-device-host",
    [string]$PreviousTaskName = "personae-agent",
    [string]$DataRoot,
    [string]$MerePanelBinary,
    [string[]]$DjinnArguments = @(),
    [ValidateRange(0, 10)]
    [int]$Priority = 5,
    [ValidateRange(1, 86400)]
    [int]$StartTimeoutSeconds = 300,
    [string]$SshProbeTarget,
    [switch]$RetirePreviousTask,
    [switch]$ConfirmLogonProof
)

$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $false

if ($RetirePreviousTask -and -not $ConfirmLogonProof) {
    throw "-RetirePreviousTask requires -ConfirmLogonProof after a real sign-out or reboot receipt."
}
if ($RetirePreviousTask -and -not $SshProbeTarget) {
    throw "-RetirePreviousTask requires -SshProbeTarget for the real login receipt."
}

function Resolve-Binary([string]$Path, [string]$Name) {
    $resolved = (Resolve-Path -LiteralPath $Path).Path
    if (-not [System.IO.Path]::IsPathFullyQualified($resolved)) {
        throw "$Name path must be absolute."
    }
    return $resolved
}

function Find-Sibling([string]$Path, [string]$Name) {
    $sibling = Join-Path (Split-Path -Parent $Path) $Name
    if (Test-Path -LiteralPath $sibling -PathType Leaf) { return $sibling }
}

function Get-InstalledProcess([string[]]$ExecutablePaths) {
    $expected = $ExecutablePaths | ForEach-Object { [System.IO.Path]::GetFullPath($_) }
    return Get-CimInstance Win32_Process |
        Where-Object {
            $_.ExecutablePath -and
            $expected -contains [System.IO.Path]::GetFullPath($_.ExecutablePath)
        }
}

function Stop-InstalledProcess([string[]]$ExecutablePaths) {
    for ($attempt = 0; $attempt -lt 40; $attempt++) {
        $running = @(Get-InstalledProcess $ExecutablePaths)
        if (-not $running) { return }
        $running | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
        Start-Sleep -Milliseconds 250
    }
    throw "could not stop $($running.ExecutablePath -join ', ')"
}

function Install-File([string]$Source, [string]$Destination) {
    $name = Split-Path -Leaf $Destination
    $replaced = "$Destination.replaced-$([guid]::NewGuid().ToString('N'))"
    if (Test-Path -LiteralPath $Destination) {
        Move-Item -LiteralPath $Destination -Destination $replaced
    }
    Copy-Item -LiteralPath $Source -Destination $Destination
    Get-ChildItem -LiteralPath (Split-Path -Parent $Destination) -Filter "$name.replaced-*" |
        Remove-Item -Force -ErrorAction SilentlyContinue
}

function Wait-Djinn([int]$ExceptPid = 0) {
    $deadline = (Get-Date).AddSeconds($StartTimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        $answer = & $installedDevice --resident-status 2>$null
        if ($LASTEXITCODE -eq 0) {
            $status = $answer -join "`n" | ConvertFrom-Json
            if ($status.ready -and
                $status.pid -ne $ExceptPid -and
                $status.pid -in @(Get-InstalledProcess $installedDevice).ProcessId) {
                return $status
            }
        }
        Start-Sleep -Milliseconds 500
    }
    throw "Djinn did not answer --resident-status within $StartTimeoutSeconds seconds; see $logFile"
}

$deviceSource = Resolve-Binary $DjinnBinary "Djinn resident"
if (-not $CustodianBinary) { $CustodianBinary = Find-Sibling $deviceSource "djinn-custodian.exe" }
if (-not $CustodianBinary) {
    throw "Djinn needs its custodian: put djinn-custodian.exe beside $deviceSource or pass -CustodianBinary."
}
$custodianSource = Resolve-Binary $CustodianBinary "custodian"
if (-not $MerePanelBinary) { $MerePanelBinary = Find-Sibling $deviceSource "mere-panel.exe" }
if ($MerePanelBinary) { $panelSource = Resolve-Binary $MerePanelBinary "Mere window" }
$nativeSource = Resolve-Binary $NativeHostBinary "native relay"
New-Item -ItemType Directory -Path $InstallRoot -Force | Out-Null
$installedDevice = Join-Path $InstallRoot "djinn.exe"
$installedCustodian = Join-Path $InstallRoot "djinn-custodian.exe"
$installedNative = Join-Path $InstallRoot "graphshell-native-host.exe"
$launcher = Join-Path $InstallRoot "djinn.vbs"
$logFile = Join-Path (Split-Path -Parent $InstallRoot) "djinn.log"

$previousTask = Get-ScheduledTask -TaskName $PreviousTaskName -ErrorAction SilentlyContinue
$previousWasRunning = $previousTask -and $previousTask.State -eq "Running"
$previousWasEnabled = $previousTask -and $previousTask.State -ne "Disabled"
$legacyTask = if ($LegacyTaskName -ne $TaskName) {
    Get-ScheduledTask -TaskName $LegacyTaskName -ErrorAction SilentlyContinue
}
$legacyWasRunning = $legacyTask -and $legacyTask.State -eq "Running"
$legacyWasEnabled = $legacyTask -and $legacyTask.State -ne "Disabled"
$newTask = Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
if ($newTask) {
    Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
}
Stop-InstalledProcess $installedDevice, $installedCustodian

Install-File $deviceSource $installedDevice
Install-File $custodianSource $installedCustodian
Install-File $nativeSource $installedNative
if ($MerePanelBinary) {
    Install-File $panelSource (Join-Path $InstallRoot "mere-panel.exe")
}

$deviceArguments = "--installed --log-file ""$logFile"""
$resolvedDataRoot = $null
if ($DataRoot) {
    $resolvedDataRoot = [System.IO.Path]::GetFullPath($DataRoot)
    $deviceArguments += " --data-root ""$resolvedDataRoot"""
}
foreach ($argument in $DjinnArguments) {
    $deviceArguments += if ($argument -match '\s') { " ""$argument""" } else { " $argument" }
}
$deviceCommand = """$installedDevice"" $deviceArguments"
$escapedDeviceCommand = $deviceCommand.Replace("""", """""")
$vbs = @"
' Djinn resident recovery loop. Task Scheduler owns this launcher; Djinn
' restarts after a crash.
'
' Personal sync is not configured here. Which graph, which lanes and which
' paired devices are owner settings, stored per Personae profile under
' %LOCALAPPDATA%\Graphshell\settings. Djinn retains this location while it
' migrates existing profiles. Editing this launcher is not how you
' change what the device synchronises.
'
' Arguments still override the settings file for a one-off run. Peer tickets
' stay arguments only: a ticket goes stale as soon as that peer rebinds, so
' pairing records a node id instead.
Set shell = CreateObject("WScript.Shell")
Do
  shell.Run "$escapedDeviceCommand", 0, True
  WScript.Sleep 5000
Loop
"@
Set-Content -LiteralPath $launcher -Value $vbs -Encoding ASCII

$action = New-ScheduledTaskAction -Execute "wscript.exe" -Argument "`"$launcher`""
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
$settings = New-ScheduledTaskSettingsSet `
    -ExecutionTimeLimit (New-TimeSpan -Seconds 0) `
    -Priority $Priority `
    -AllowStartIfOnBatteries `
    -DontStopIfGoingOnBatteries
$principal = New-ScheduledTaskPrincipal `
    -UserId $env:USERNAME `
    -LogonType Interactive `
    -RunLevel Limited
Register-ScheduledTask `
    -TaskName $TaskName `
    -Action $action `
    -Trigger $trigger `
    -Settings $settings `
    -Principal $principal `
    -Description "Djinn desktop resident and identity custody" `
    -Force | Out-Null

try {
    if ($previousTask) {
        Disable-ScheduledTask -TaskName $PreviousTaskName | Out-Null
        Stop-ScheduledTask -TaskName $PreviousTaskName -ErrorAction SilentlyContinue
    }
    if ($legacyTask) {
        Disable-ScheduledTask -TaskName $LegacyTaskName | Out-Null
        Stop-ScheduledTask -TaskName $LegacyTaskName -ErrorAction SilentlyContinue
    }
    $personaeExecutable = Join-Path $env:LOCALAPPDATA "personae\bin\personae-agent.exe"
    if (Test-Path -LiteralPath $personaeExecutable) {
        Stop-InstalledProcess $personaeExecutable
    }

    Write-Host "Starting Djinn. If it asks for the vault passphrase, answer within $StartTimeoutSeconds seconds."
    Start-ScheduledTask -TaskName $TaskName
    $first = Wait-Djinn
    Stop-Process -Id $first.pid -Force -ErrorAction Stop
    $replacement = Wait-Djinn $first.pid

    if ($SshProbeTarget) {
        & ssh `
            -o BatchMode=yes `
            -o PasswordAuthentication=no `
            -o KbdInteractiveAuthentication=no `
            -o PreferredAuthentications=publickey `
            -o ConnectTimeout=5 `
            $SshProbeTarget `
            "printf djinn-resident"
        if ($LASTEXITCODE -ne 0) {
            throw "the real SSH login probe failed"
        }
    }

    if ($RetirePreviousTask -and $previousTask) {
        Unregister-ScheduledTask -TaskName $PreviousTaskName -Confirm:$false
    }

    $firewallRule = "New-NetFirewallRule -DisplayName 'Djinn resident' -Direction Inbound " +
        "-Action Allow -Profile Private -Program '$installedDevice'"
    $ruled = Get-NetFirewallApplicationFilter -PolicyStore ActiveStore |
        Where-Object { $_.Program -and $_.Program.Equals($installedDevice, [StringComparison]::OrdinalIgnoreCase) }
    if (!$ruled) {
        Write-Host "No firewall rule names $installedDevice. In an elevated PowerShell, once:"
        Write-Host "  $firewallRule"
    }

    [pscustomobject]@{
        schema = "mere.djinn.windows-cutover/v2"
        task = $TaskName
        priority = $Priority
        build = $replacement.build
        first_pid = $first.pid
        replacement_pid = $replacement.pid
        custodian = $installedCustodian
        custodian_pid = (Get-InstalledProcess $installedCustodian | Select-Object -First 1).ProcessId
        ssh_probe = if ($SshProbeTarget) { $SshProbeTarget } else { $null }
        data_root = $resolvedDataRoot
        previous_task_disabled = [bool]($previousTask -and -not $RetirePreviousTask)
        previous_task_retired = [bool]$RetirePreviousTask
        legacy_task_disabled = [bool]$legacyTask
        native_relay = $installedNative
        firewall_rule = if ($ruled) { 'present' } else { $firewallRule }
    }
} catch {
    Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
    Stop-InstalledProcess $installedDevice, $installedCustodian
    if ($newTask) {
        Disable-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue | Out-Null
    } else {
        Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false -ErrorAction SilentlyContinue
    }
    if ($previousTask -and $previousWasEnabled) {
        Enable-ScheduledTask -TaskName $PreviousTaskName | Out-Null
        if ($previousWasRunning) {
            Start-ScheduledTask -TaskName $PreviousTaskName
        }
    }
    if ($legacyTask -and $legacyWasEnabled) {
        Enable-ScheduledTask -TaskName $LegacyTaskName | Out-Null
        if ($legacyWasRunning) {
            Start-ScheduledTask -TaskName $LegacyTaskName
        }
    }
    throw
}

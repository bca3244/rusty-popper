<#
.SYNOPSIS
    Switches the cabinet back to starting Pinup Popper at logon.

.DESCRIPTION
    Disables the "Run Rusty Popper" scheduled task (it is kept, not deleted, so
    Enable-RustyPopperStartup.ps1 can turn it back on) and re-enables Pinup
    Popper's own "Run Pinup Popper" task. Popper shortcuts that
    Enable-RustyPopperStartup.ps1 moved out of a Startup folder go back.

    Changing Popper's task needs administrator rights, so the script asks to
    elevate if it isn't already running as admin.

.EXAMPLE
    .\Disable-RustyPopperStartup.ps1
.EXAMPLE
    .\Disable-RustyPopperStartup.ps1 -WhatIf
#>
[CmdletBinding(SupportsShouldProcess)]
param(
    [string]$TaskName = 'Run Rusty Popper',
    [string]$PopperTaskName = 'Run Pinup Popper',
    # This user's Startup folder, passed through when elevating (an elevated
    # copy may run as another account).
    [string]$UserStartup = [Environment]::GetFolderPath('Startup')
)
$ErrorActionPreference = 'Stop'

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin -and -not $WhatIfPreference) {
    Write-Host "Asking for administrator rights (needed to change Popper's startup task)..."
    $relaunch = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"",
        '-TaskName', "`"$TaskName`"", '-PopperTaskName', "`"$PopperTaskName`"", '-UserStartup', "`"$UserStartup`"")
    Start-Process powershell.exe -Verb RunAs -ArgumentList $relaunch -Wait
    exit
}

# 1. Rusty Popper's task: disable (keep it for later).
$ours = Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
if (-not $ours) {
    Write-Host "No '$TaskName' task found."
} elseif ($ours.State -eq 'Disabled') {
    Write-Host "'$TaskName' is already disabled."
} elseif ($PSCmdlet.ShouldProcess($TaskName, 'Disable')) {
    Disable-ScheduledTask -TaskName $TaskName | Out-Null
    Write-Host "Disabled '$TaskName'."
}

# 2. Popper shortcuts moved out of the Startup folders: put them back.
$backup = Join-Path $PSScriptRoot 'disabled-startup'
$manifest = Join-Path $backup 'startup-items.json'
$restored = 0
if (Test-Path -LiteralPath $manifest) {
    $left = @()
    # (Windows PowerShell hands a JSON array on as one object: the ForEach-Object unrolls it.)
    # A list that can't be read is reported, and Popper's task still comes back below.
    $keepManifest = $false
    $entries = @()
    try {
        $entries = @((Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json) | ForEach-Object { $_ } | Where-Object { $_.File -and $_.Original })
    } catch {
        Write-Warning "Couldn't read $manifest ($_); put any shortcuts in $backup back by hand."
        $keepManifest = $true
    }
    foreach ($m in $entries) {
        $from = Join-Path $backup $m.File
        if (-not (Test-Path -LiteralPath $from)) { continue }
        if (Test-Path -LiteralPath $m.Original) {
            Write-Warning "'$($m.Original)' is already there; keeping the moved copy in $backup."
            $left += $m
        } elseif ($PSCmdlet.ShouldProcess($m.Original, 'Put back in the Startup folder')) {
            try {
                New-Item -ItemType Directory -Force -Path (Split-Path $m.Original) | Out-Null
                Move-Item -LiteralPath $from -Destination $m.Original
                Write-Host "Put '$($m.Original)' back."
                $restored++
            } catch {
                Write-Warning "Couldn't put '$($m.Original)' back: $_"
                $left += $m
            }
        } else {
            $left += $m
        }
    }
    if (-not $WhatIfPreference -and -not $keepManifest) {
        try {
            if ($left) {
                ConvertTo-Json -InputObject @($left) | Set-Content -LiteralPath $manifest -Encoding UTF8
            } else {
                Remove-Item -LiteralPath $manifest
                if (-not (Get-ChildItem -LiteralPath $backup -Force)) { Remove-Item -LiteralPath $backup }
            }
        } catch { Write-Warning "Couldn't update $manifest`: $_" }
    }
}

# v0.2.60 moved them into a "Disabled by Rusty Popper" folder inside the
# Startup folder instead: put those back too.
foreach ($dir in @($UserStartup, [Environment]::GetFolderPath('CommonStartup')) | Where-Object { $_ } | Select-Object -Unique) {
    $aside = Join-Path $dir 'Disabled by Rusty Popper'
    if (-not (Test-Path -LiteralPath $aside)) { continue }
    foreach ($f in Get-ChildItem -LiteralPath $aside -File -Force) {
        if (Test-Path -LiteralPath (Join-Path $dir $f.Name)) { continue }
        if ($PSCmdlet.ShouldProcess($f.FullName, "Move back to '$dir'")) {
            try {
                Move-Item -LiteralPath $f.FullName -Destination (Join-Path $dir $f.Name)
                Write-Host "Put '$($f.Name)' back in $dir."
                $restored++
            } catch { Write-Warning "Couldn't put '$($f.Name)' back: $_" }
        }
    }
    if (-not $WhatIfPreference -and -not (Get-ChildItem -LiteralPath $aside -Force)) {
        Remove-Item -LiteralPath $aside -ErrorAction SilentlyContinue
    }
}

# 3. Pinup Popper's task: enable it again.
$popper = Get-ScheduledTask -TaskName $PopperTaskName -ErrorAction SilentlyContinue
if (-not $popper -and $restored -gt 0) {
    Write-Host "No '$PopperTaskName' task found; Popper starts from its Startup folder shortcut."
} elseif (-not $popper) {
    Write-Warning "No '$PopperTaskName' task found. Re-create it in PinUp Popper's setup, or start PinUpMenu.exe another way."
} elseif ($popper.State -ne 'Disabled') {
    Write-Host "'$PopperTaskName' is already enabled."
} elseif ($PSCmdlet.ShouldProcess($PopperTaskName, 'Enable')) {
    Enable-ScheduledTask -TaskName $PopperTaskName | Out-Null
    Write-Host "Enabled '$PopperTaskName'."
}

Write-Host 'Done: Pinup Popper will start at the next logon.'
if ($isAdmin -and -not $WhatIfPreference) { Start-Sleep -Seconds 3 }  # let the elevated window be read

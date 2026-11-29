<#
.SYNOPSIS
    Makes the cabinet start Rusty Popper at logon instead of Pinup Popper.

.DESCRIPTION
    Creates (or re-enables) the "Run Rusty Popper" scheduled task, which starts
    rusty-popper.exe when this user logs on, and disables Pinup Popper's own
    "Run Pinup Popper" task so the two front ends don't both start.

    Some setups start Popper from a shortcut in a Startup folder instead (this
    user's, %AppData%\Microsoft\Windows\Start Menu\Programs\Startup, or the
    all-users one). Those shortcuts are moved into a "disabled-startup" folder
    next to this script, and put back by Disable-RustyPopperStartup.ps1.

    Changing Popper's task needs administrator rights, so the script asks to
    elevate if it isn't already running as admin. Nothing is deleted: run
    Disable-RustyPopperStartup.ps1 to switch back.

.PARAMETER ExePath
    Path to rusty-popper.exe. Defaults to the copy next to this script.

.EXAMPLE
    .\Enable-RustyPopperStartup.ps1
.EXAMPLE
    .\Enable-RustyPopperStartup.ps1 -WhatIf
#>
[CmdletBinding(SupportsShouldProcess)]
param(
    # Empty: the copy next to this script (set below: Windows PowerShell 5.1
    # can leave $PSScriptRoot empty while the defaults are worked out).
    [string]$ExePath = '',
    [string]$TaskName = 'Run Rusty Popper',
    [string]$PopperTaskName = 'Run Pinup Popper',
    # The account the logon task is for. Defaults to whoever runs the script;
    # passed through when the script re-launches itself elevated.
    [string]$ForUser = "$env:USERDOMAIN\$env:USERNAME",
    # That account's Startup folder, also passed through when elevating (an
    # elevated run under another admin account would see that account's).
    [string]$UserStartup = [Environment]::GetFolderPath('Startup')
)
$ErrorActionPreference = 'Stop'
if (-not $ExePath) { $ExePath = Join-Path $PSScriptRoot 'rusty-popper.exe' }

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin -and -not $WhatIfPreference) {
    Write-Host "Asking for administrator rights (needed to change Popper's startup task)..."
    $relaunch = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"",
        '-ExePath', "`"$ExePath`"", '-TaskName', "`"$TaskName`"",
        '-PopperTaskName', "`"$PopperTaskName`"", '-ForUser', "`"$ForUser`"", '-UserStartup', "`"$UserStartup`"")
    Start-Process powershell.exe -Verb RunAs -ArgumentList $relaunch -Wait
    exit
}

if (-not (Test-Path $ExePath)) { throw "rusty-popper.exe not found at $ExePath (pass -ExePath)" }
$ExePath = (Resolve-Path $ExePath).Path

# 1. Rusty Popper's logon task: create it, or point it at this exe and enable it.
if ($PSCmdlet.ShouldProcess($TaskName, "Start $ExePath at logon for $ForUser")) {
    $action = New-ScheduledTaskAction -Execute $ExePath -WorkingDirectory (Split-Path $ExePath)
    if (Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue) {
        Set-ScheduledTask -TaskName $TaskName -Action $action | Out-Null
        Enable-ScheduledTask -TaskName $TaskName | Out-Null
    } else {
        $trigger = New-ScheduledTaskTrigger -AtLogOn -User $ForUser
        $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
        $principal = New-ScheduledTaskPrincipal -UserId $ForUser -LogonType Interactive -RunLevel Limited
        Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $trigger -Settings $settings -Principal $principal `
            -Description 'Starts Rusty Popper (alternate Pinup Popper front end) at logon.' | Out-Null
    }
    Write-Host "Enabled '$TaskName' -> $ExePath"
}

# 2. Pinup Popper's task: disable it so it doesn't start as well.
$popper = Get-ScheduledTask -TaskName $PopperTaskName -ErrorAction SilentlyContinue
if (-not $popper) {
    Write-Host "No '$PopperTaskName' task found, nothing to disable."
} elseif ($popper.State -eq 'Disabled') {
    Write-Host "'$PopperTaskName' is already disabled."
} elseif ($PSCmdlet.ShouldProcess($PopperTaskName, 'Disable')) {
    Disable-ScheduledTask -TaskName $PopperTaskName | Out-Null
    Write-Host "Disabled '$PopperTaskName'."
}

# 3. Popper shortcuts in the Startup folders: move them aside (with a list of
#    where each came from, for Disable-RustyPopperStartup.ps1).
function Test-PopperItem([IO.FileInfo]$File) {
    if ($File.Name -like '*rusty*') { return $false }
    if ($File.Name -like '*pinup*popper*' -or $File.Name -like '*pinupmenu*') { return $true }
    $text = switch ($File.Extension.ToLowerInvariant()) {
        '.lnk' {
            try {
                $lnk = (New-Object -ComObject WScript.Shell).CreateShortcut($File.FullName)
                "$($lnk.TargetPath) $($lnk.Arguments)"
            } catch { '' }
        }
        { $_ -in '.bat', '.cmd', '.ps1', '.vbs' } { Get-Content -LiteralPath $File.FullName -Raw -ErrorAction SilentlyContinue }
        default { '' }
    }
    return ($text -match 'PinUpMenu') -and ($text -notmatch 'rusty-popper')
}
$backup = Join-Path $PSScriptRoot 'disabled-startup'
$manifest = Join-Path $backup 'startup-items.json'
$folders = @($UserStartup, [Environment]::GetFolderPath('CommonStartup')) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -Unique
$found = foreach ($dir in $folders) {
    Get-ChildItem -LiteralPath $dir -File -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -ne 'desktop.ini' -and (Test-PopperItem $_) }
    # v0.2.60 kept them in a folder inside the Startup folder, which Windows
    # can open at logon: move those here too (they go back to the Startup folder).
    $aside = Join-Path $dir 'Disabled by Rusty Popper'
    if (Test-Path -LiteralPath $aside) {
        foreach ($f in Get-ChildItem -LiteralPath $aside -File -Force) {
            if ($PSCmdlet.ShouldProcess($f.FullName, "Move back to '$dir' first")) {
                if (-not (Test-Path -LiteralPath (Join-Path $dir $f.Name))) {
                    Move-Item -LiteralPath $f.FullName -Destination (Join-Path $dir $f.Name)
                    Get-Item -LiteralPath (Join-Path $dir $f.Name) | Where-Object { Test-PopperItem $_ }
                }
            }
        }
        if (-not $WhatIfPreference -and -not (Get-ChildItem -LiteralPath $aside -Force)) { Remove-Item -LiteralPath $aside -ErrorAction SilentlyContinue }
    }
}
if (-not $found) {
    Write-Host 'No Pinup Popper shortcuts in the Startup folders.'
} else {
    # (Windows PowerShell hands a JSON array on as one object: the ForEach-Object unrolls it.)
    $moved = @(if (Test-Path -LiteralPath $manifest) { (Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json) | ForEach-Object { $_ } })
    foreach ($item in $found) {
        if (-not $PSCmdlet.ShouldProcess($item.FullName, "Move to $backup")) { continue }
        New-Item -ItemType Directory -Force -Path $backup | Out-Null
        $earlier = $moved | Where-Object { $_.Original -eq $item.FullName } | Select-Object -First 1
        if ($earlier) {
            # Moved aside before and made again since (by Popper's setup, say):
            # the new copy replaces the one kept, so the list has it once.
            Move-Item -LiteralPath $item.FullName -Destination (Join-Path $backup $earlier.File) -Force
        } else {
            # A unique name in the backup folder: the same name can be in both Startup folders.
            $name = $item.Name
            for ($i = 2; Test-Path -LiteralPath (Join-Path $backup $name); $i++) { $name = "$($item.BaseName) ($i)$($item.Extension)" }
            Move-Item -LiteralPath $item.FullName -Destination (Join-Path $backup $name)
            $moved += [pscustomobject]@{ File = $name; Original = $item.FullName }
        }
        # Written after each move, so a failure part-way still leaves a full list.
        ConvertTo-Json -InputObject @($moved) | Set-Content -LiteralPath $manifest -Encoding UTF8
        Write-Host "Moved '$($item.FullName)' out of the Startup folder."
    }
}

Write-Host 'Done: Rusty Popper will start at the next logon.'
if ($isAdmin -and -not $WhatIfPreference) { Start-Sleep -Seconds 3 }  # let the elevated window be read

# Remove scheduled tasks left behind by meshlink development tests.
# Run from an elevated or normal user PowerShell; unregistering own tasks needs no elevation.
Get-ScheduledTask -ErrorAction SilentlyContinue |
    Where-Object { $_.TaskName -like 'Meshlink*' } |
    ForEach-Object {
        try {
            Unregister-ScheduledTask -TaskName $_.TaskName -Confirm:$false -ErrorAction Stop
            Write-Output "removed $($_.TaskName)"
        } catch {
            Write-Output "failed $($_.TaskName): $($_.Exception.Message)"
        }
    }

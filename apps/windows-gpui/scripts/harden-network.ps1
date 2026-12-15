# Switch the active home network to Private and scope meshlink firewall rules to Private + Tailscale.
# Requires an elevated PowerShell (Run as Administrator).
$ErrorActionPreference = 'Continue'

Get-NetConnectionProfile | ForEach-Object {
    if ($_.NetworkCategory -eq 'Public') {
        try {
            Set-NetConnectionProfile -InterfaceIndex $_.InterfaceIndex -NetworkCategory Private -ErrorAction Stop
            Write-Output "private: $($_.Name)"
        } catch {
            Write-Output "failed to set private: $($_.Name): $($_.Exception.Message)"
        }
    }
}

$rules = 'meshlink control', 'meshlink input', 'meshlink pairing', 'meshlink mdns'
Get-NetFirewallRule -DisplayName $rules -ErrorAction SilentlyContinue | Remove-NetFirewallRule

$program = Join-Path $env:LOCALAPPDATA 'meshlink\meshlinkd.exe'
$remotes = @('LocalSubnet', '100.64.0.0/10')
New-NetFirewallRule -DisplayName 'meshlink control' -Direction Inbound -Action Allow -Protocol TCP -LocalPort 47800 -Profile Private -RemoteAddress $remotes -Program $program | Out-Null
New-NetFirewallRule -DisplayName 'meshlink input' -Direction Inbound -Action Allow -Protocol UDP -LocalPort 47801 -Profile Private -RemoteAddress $remotes -Program $program | Out-Null
New-NetFirewallRule -DisplayName 'meshlink pairing' -Direction Inbound -Action Allow -Protocol TCP -LocalPort 47802 -Profile Private -RemoteAddress $remotes -Program $program | Out-Null
New-NetFirewallRule -DisplayName 'meshlink mdns' -Direction Inbound -Action Allow -Protocol UDP -LocalPort 5353 -Profile Private -RemoteAddress LocalSubnet -Program $program | Out-Null
Get-NetFirewallRule -DisplayName $rules | Select-Object DisplayName, Profile, Enabled | Format-Table -AutoSize

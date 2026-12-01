# Grape - lista adaptadores IPv4 ativos e vizinhos conhecidos.
# Saida JSON consumida por src/Support/NetworkInterfaceDetector.php.
$ErrorActionPreference = 'SilentlyContinue'
$rows = @()

foreach ($cfg in @(Get-NetIPConfiguration -Detailed)) {
    $adapter = $cfg.NetAdapter
    if (-not $adapter -or $adapter.Status -ne 'Up') { continue }

    $gateway = ''
    $metric = 9999
    $gw = @($cfg.IPv4DefaultGateway) | Select-Object -First 1
    if ($gw) {
        $gateway = [string]$gw.NextHop
        if ($null -ne $gw.RouteMetric) { $metric = [int]$gw.RouteMetric }
    }

    $neighbors = @()
    if ($null -ne $cfg.InterfaceIndex) {
        $neighbors = @(Get-NetNeighbor -InterfaceIndex $cfg.InterfaceIndex -AddressFamily IPv4 |
            Where-Object { $_.State -in @('Reachable', 'Stale', 'Delay', 'Probe', 'Permanent') } |
            ForEach-Object { [string]$_.IPAddress })
    }

    foreach ($addr in @($cfg.IPv4Address)) {
        if (-not $addr -or -not $addr.IPAddress) { continue }
        $rows += [pscustomobject]@{
            alias = [string]$cfg.InterfaceAlias
            description = [string]$adapter.InterfaceDescription
            status = [string]$adapter.Status
            interfaceIndex = [int]$cfg.InterfaceIndex
            ip = [string]$addr.IPAddress
            prefix = [int]$addr.PrefixLength
            gateway = $gateway
            metric = $metric
            neighbors = @($neighbors)
        }
    }
}

if ($rows.Count -eq 0) {
    '[]'
} else {
    ConvertTo-Json -InputObject @($rows) -Compress -Depth 4
}

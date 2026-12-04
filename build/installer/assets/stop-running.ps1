param(
    [Parameter(Mandatory = $true)]
    [string]$Root
)

$ErrorActionPreference = "SilentlyContinue"
$processNames = @(
    "Grape.exe",
    "GrapeUpdater.exe",
    "GrapeBootstrap.exe",
    "php.exe",
    "php-cgi.exe",
    "caddy.exe",
    "mysqld.exe",
    "mariadbd.exe",
    "mariadb-install-db.exe",
    "mysql_install_db.exe",
    "msedgewebview2.exe"
)

$rootPath = [System.IO.Path]::GetFullPath($Root).TrimEnd("\") + "\"

function Get-AppProcesses {
    @(Get-CimInstance Win32_Process | Where-Object {
        $_.ExecutablePath -and
        ($processNames -contains $_.Name) -and
        $_.ExecutablePath.StartsWith($rootPath, [System.StringComparison]::OrdinalIgnoreCase)
    })
}

$appProcesses = Get-AppProcesses
if ($appProcesses.Count -eq 0) { exit 0 }

# Fecha a janela do launcher antes de derrubar os servicos, para ele nao
# reiniciar o banco enquanto a atualizacao esta sendo preparada.
$launchers = @($appProcesses | Where-Object { $_.Name -eq "Grape.exe" -or $_.Name -eq "GrapeUpdater.exe" })
foreach ($item in $launchers) {
    $launcher = Get-Process -Id $item.ProcessId -ErrorAction SilentlyContinue
    if ($launcher) { [void]$launcher.CloseMainWindow() }
}
if ($launchers.Count -gt 0) { Start-Sleep -Seconds 2 }

# O MariaDB recebe shutdown limpo antes do encerramento forcado.
$dbProcesses = @($appProcesses | Where-Object { $_.Name -eq "mysqld.exe" -or $_.Name -eq "mariadbd.exe" })
if ($dbProcesses.Count -gt 0) {
    $admin = Join-Path $rootPath "portable\mariadb\bin\mariadb-admin.exe"
    if (Test-Path -LiteralPath $admin) {
        & $admin --protocol=tcp --host=127.0.0.1 --port=33070 --user=root --connect-timeout=3 shutdown 2>$null | Out-Null
        $dbDeadline = (Get-Date).AddSeconds(10)
        while ((Get-Date) -lt $dbDeadline) {
            $remainingDb = @(Get-AppProcesses | Where-Object { $_.Name -eq "mysqld.exe" -or $_.Name -eq "mariadbd.exe" })
            if ($remainingDb.Count -eq 0) { break }
            Start-Sleep -Milliseconds 250
        }
    }
}

$appProcesses = Get-AppProcesses
foreach ($item in $appProcesses) {
    Stop-Process -Id $item.ProcessId -Force -ErrorAction SilentlyContinue
}

$deadline = (Get-Date).AddSeconds(10)
while ($true) {
    $remaining = Get-AppProcesses
    if ($remaining.Count -eq 0) { exit 0 }
    if ((Get-Date) -ge $deadline) { exit 2 }
    Start-Sleep -Milliseconds 250
}


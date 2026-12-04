@echo off
setlocal EnableExtensions EnableDelayedExpansion

cd /d "%~dp0.."
set "PROJECT_DIR=%CD%"
set "GRAPE_ROOT=%PROJECT_DIR%"

echo Parando servicos do Grape...
echo.

REM Encerra somente processos cujo executavel esta dentro DESTA pasta. Nunca
REM usamos trechos de linha de comando, para nao atingir outro projeto.
powershell -NoProfile -ExecutionPolicy Bypass -Command "$raiz = $env:GRAPE_ROOT.TrimEnd('\') + '\'; $nomes = @('php','php-cgi','caddy','mysqld','mariadbd','mariadb-install-db','mysql_install_db'); $alvo = @(Get-Process -Name $nomes -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($raiz, [System.StringComparison]::OrdinalIgnoreCase) }); $mysql = @($alvo | Where-Object { $_.ProcessName -eq 'mysqld' -or $_.ProcessName -eq 'mariadbd' }); if ($mysql.Count -gt 0) { $admin = Join-Path $raiz 'portable\mariadb\bin\mariadb-admin.exe'; if (Test-Path -LiteralPath $admin) { & $admin --protocol=tcp --host=127.0.0.1 --port=33070 --user=root --connect-timeout=3 shutdown 2>$null | Out-Null; Start-Sleep -Seconds 2 } }; foreach ($p in $alvo) { try { if (Get-Process -Id $p.Id -ErrorAction SilentlyContinue) { Stop-Process -Id $p.Id -Force -ErrorAction Stop; Write-Host (' [ok] ' + $p.ProcessName + ' PID ' + $p.Id + ' encerrado') } } catch {} }; $deadline = (Get-Date).AddSeconds(8); while ((Get-Date) -lt $deadline) { $rest = @(Get-Process -Name $nomes -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($raiz, [System.StringComparison]::OrdinalIgnoreCase) }); if ($rest.Count -eq 0) { break }; foreach ($p in $rest) { try { if (Get-Process -Id $p.Id -ErrorAction SilentlyContinue) { Stop-Process -Id $p.Id -Force -ErrorAction Stop; Write-Host (' [ok] ' + $p.ProcessName + ' PID ' + $p.Id + ' encerrado') } } catch {} }; Start-Sleep -Milliseconds 250 }"

echo.
echo Verificando portas...
set "LIVRES=1"
for %%P in (33070 8181 8182 8443) do (
    netstat -ano -p tcp | findstr /r /c:":%%P .*LISTENING" >nul 2>&1
    if errorlevel 1 (
        echo   porta %%P: livre
    ) else (
        echo   porta %%P: ainda ocupada por outro programa
        set "LIVRES=0"
    )
)

echo.
if "!LIVRES!"=="1" (
    echo Tudo parado.
) else (
    echo Atencao: alguma porta continua ocupada. O Grape nao encerra processos de terceiros.
)
echo.
if not defined GRAPE_HEADLESS pause
exit /b 0
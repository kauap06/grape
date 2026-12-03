@echo off
setlocal EnableExtensions EnableDelayedExpansion

REM ---------------------------------------------------------------------------
REM Grape - inicializacao dos servicos locais
REM
REM Modos:
REM   manual              -> instala a CA no usuario atual e mantem o console.
REM   GRAPE_HEADLESS=1    -> sem janelas, sem pausas (usado pelo Grape.exe).
REM   GRAPE_LAUNCHER=1    -> o launcher pergunta e instala a CA no usuario.
REM
REM O arquivo logs\startup-status.txt e reescrito a cada etapa. O launcher le
REM esse arquivo para mostrar progresso e diagnosticar a etapa que falhou.
REM ---------------------------------------------------------------------------

cd /d "%~dp0.."
set "PROJECT_DIR=%CD%"
set "PATH=%PROJECT_DIR%\portable\php;%PROJECT_DIR%\portable\caddy;%PATH%"
set "HIDDEN="
if defined GRAPE_HEADLESS set "HIDDEN=/b"
if not exist "%PROJECT_DIR%\logs" mkdir "%PROJECT_DIR%\logs" >nul 2>&1
set "STATUS_FILE=%PROJECT_DIR%\logs\startup-status.txt"

call :stage PREPARING "Preparando os componentes do Grape" "Grape"

REM ---- Dependencias obrigatorias: tudo vem dentro do pacote -----------------
set "PHP_EXE=%PROJECT_DIR%\portable\php\php.exe"
set "MYSQLD_EXE=%PROJECT_DIR%\portable\mariadb\bin\mysqld.exe"
set "MYSQL_INSTALL_EXE=%PROJECT_DIR%\portable\mariadb\bin\mariadb-install-db.exe"
set "MYSQL_ADMIN_EXE=%PROJECT_DIR%\portable\mariadb\bin\mariadb-admin.exe"
set "CADDY_EXE=%PROJECT_DIR%\portable\caddy\caddy.exe"

if not exist "%PHP_EXE%" call :fail DEPENDENCIES "PHP" "O PHP incluido no Grape nao foi encontrado. Reinstale o aplicativo." 10
if not exist "%MYSQLD_EXE%" call :fail DEPENDENCIES "MariaDB" "O MariaDB incluido no Grape nao foi encontrado. Reinstale o aplicativo." 10
if not exist "%MYSQL_INSTALL_EXE%" call :fail DEPENDENCIES "MariaDB" "O inicializador do MariaDB nao foi encontrado. Reinstale o aplicativo." 10
if not exist "%CADDY_EXE%" call :fail DEPENDENCIES "Caddy" "O servidor HTTPS incluido no Grape nao foi encontrado. Reinstale o aplicativo." 10
if not exist "%PROJECT_DIR%\vendor\autoload.php" call :fail DEPENDENCIES "PHP" "As dependencias PHP nao foram incluidas no pacote. Reinstale o aplicativo." 10
if not exist "%PROJECT_DIR%\database\bootstrap.php" call :fail DEPENDENCIES "Banco de dados" "O inicializador do banco de dados nao foi encontrado. Reinstale o aplicativo." 10
if not exist "%PROJECT_DIR%\database\migrate.php" call :fail DEPENDENCIES "Banco de dados" "O migrador do banco de dados nao foi encontrado. Reinstale o aplicativo." 10
if not exist "%PROJECT_DIR%\deploy\Caddyfile" call :fail DEPENDENCIES "Caddy" "A configuracao HTTPS nao foi encontrada. Reinstale o aplicativo." 10
if not exist "%PROJECT_DIR%\deploy\Caddyfile.internal" call :fail DEPENDENCIES "Caddy" "A configuracao HTTPS de compatibilidade nao foi encontrada. Reinstale o aplicativo." 10
if not exist "%PROJECT_DIR%\deploy\ca\guest-installer-template.bat" call :fail DEPENDENCIES "Certificado" "O modelo do instalador de certificado nao foi encontrado. Reinstale o aplicativo." 10

REM ---- OPcache ---------------------------------------------------------------
set "OPCACHE_DIR=%PROJECT_DIR%\portable\php\opcache"
if not exist "%OPCACHE_DIR%" mkdir "%OPCACHE_DIR%" >nul 2>&1
set "PHP_INI_SCAN_DIR=%PROJECT_DIR%\portable\php\conf.d"
if not exist "%PHP_INI_SCAN_DIR%" mkdir "%PHP_INI_SCAN_DIR%" >nul 2>&1
> "%PHP_INI_SCAN_DIR%\zz-opcache.ini" echo opcache.file_cache="%OPCACHE_DIR%"
>> "%PHP_INI_SCAN_DIR%\zz-opcache.ini" echo opcache.file_cache_fallback=1
>> "%PHP_INI_SCAN_DIR%\zz-opcache.ini" echo opcache.enable_cli=0

"%PHP_EXE%" -r "exit(PHP_VERSION_ID >= 80200 ? 0 : 2);" >nul 2>&1
if errorlevel 2 call :fail DEPENDENCIES "PHP" "O PHP incluido precisa ser 8.2 ou superior. Reinstale o aplicativo." 10
if errorlevel 1 call :fail DEPENDENCIES "PHP" "Nao foi possivel executar o PHP incluido no Grape. Reinstale o aplicativo." 10

call :stage DEPENDENCIES "Verificando portas e processos anteriores" "Rede"

REM ---- Limpeza restrita a processos DESTA pasta ---------------------------------
REM Nunca encerramos PHP/Caddy/MariaDB de outro programa. Processos de terceiros
REM sao apenas identificados e o usuario recebe uma mensagem clara.
set "NEED_CLEAN=0"
for %%P in (8181 8182 8443 33070) do (
    call :port_pid %%P
    if defined PORT_PID set "NEED_CLEAN=1"
)
if "!NEED_CLEAN!"=="1" (
    echo Limpando somente processos anteriores do Grape...
    set "GRAPE_ROOT=%PROJECT_DIR%"
    powershell -NoProfile -ExecutionPolicy Bypass -Command "$raiz = $env:GRAPE_ROOT.TrimEnd('\') + '\'; $alvo = @(Get-Process -Name php,caddy,mysqld -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($raiz, [System.StringComparison]::OrdinalIgnoreCase) }); foreach ($p in $alvo) { try { Stop-Process -Id $p.Id -Force -ErrorAction Stop; Write-Host ('  [encerrado] ' + $p.ProcessName + ' PID ' + $p.Id) } catch {} }"
    ping -n 3 -w 1000 127.0.0.1 >nul 2>&1
)

for %%P in (8181 8182 8443 33070) do (
    call :port_pid %%P
    if defined PORT_PID (
        call :port_name !PORT_PID! PORT_NAME
        call :fail PORTS "Rede" "A porta %%P ja esta em uso pelo processo !PORT_NAME! PID !PORT_PID!. Feche esse programa e tente novamente. O Grape nao encerra processos de terceiros." 11
    )
)

REM ---- MariaDB ----------------------------------------------------------------
call :stage DATABASE "Preparando o banco de dados" "MariaDB"
set "DB_DIR=%PROJECT_DIR%\portable\mariadb\data"
if not exist "%DB_DIR%" mkdir "%DB_DIR%" >nul 2>&1

if not exist "%DB_DIR%\mysql" (
    call :stage DATABASE "Criando o banco de dados inicial" "MariaDB"
    > "%PROJECT_DIR%\logs\mysql-init.log" echo Inicializando MariaDB em %DATE% %TIME%
    "%MYSQL_INSTALL_EXE%" --datadir="%DB_DIR%" --default-user >> "%PROJECT_DIR%\logs\mysql-init.log" 2>&1
    if !errorlevel! NEQ 0 call :fail DATABASE "MariaDB" "Nao foi possivel criar o banco de dados inicial. Consulte logs\mysql-init.log." 20
    if not exist "%DB_DIR%\mysql" call :fail DATABASE "MariaDB" "O banco de dados inicial nao foi criado corretamente. Consulte logs\mysql-init.log." 20
)

call :stage DATABASE "Iniciando o MariaDB" "MariaDB"
start "Grape MariaDB (33070)" %HIDDEN% /D "%PROJECT_DIR%" cmd /c ""%MYSQLD_EXE%" --datadir="%DB_DIR%" --port=33070 --bind-address=127.0.0.1 --local-infile=0 --skip-name-resolve --performance-schema=OFF --console > "%PROJECT_DIR%\logs\mysql.log" 2>&1"

set "DB_PORT_OK=0"
for /l %%n in (1,1,30) do (
    if !DB_PORT_OK! EQU 0 (
        call :port_pid 33070
        if defined PORT_PID set "DB_PORT_OK=1"
        if !DB_PORT_OK! EQU 0 ping -n 2 -w 1000 127.0.0.1 >nul 2>&1
    )
)
if !DB_PORT_OK! EQU 0 call :fail DATABASE "MariaDB" "O MariaDB nao abriu a porta local 33070. Consulte logs\mysql.log." 21

REM O bootstrap e repetido ate o banco aceitar conexoes. Isso elimina a corrida
REM entre o processo mysqld e o primeiro acesso PDO.
call :stage DATABASE "Inicializando o banco de dados" "MariaDB"
REM O log central pode estar aberto por antivirus/leitor e recusar anexos.
REM Cada tentativa grava em um arquivo temporario exclusivo e so o resultado
REM final vai para database-bootstrap.log.
set "DB_LOG=%PROJECT_DIR%\logs\database-bootstrap.log"
set "DB_TRY_LOG=%TEMP%\grape-db-bootstrap-%RANDOM%-%RANDOM%.log"
> "!DB_TRY_LOG!" echo Preparando banco em %DATE% %TIME%
set "DB_OK=0"
for /l %%n in (1,1,45) do (
 if !DB_OK! EQU 0 (
 "%PHP_EXE%" "%PROJECT_DIR%\database\bootstrap.php" > "!DB_TRY_LOG!" 2>&1
 if !errorlevel! EQU 0 (
 set "DB_OK=1"
 ) else (
 >> "!DB_TRY_LOG!" echo Tentativa %%n falhou com codigo !errorlevel!.
 findstr /I /C:"Acesso negado." /C:"Access is denied." "!DB_TRY_LOG!" >nul 2>&1
 if not errorlevel 1 (
 type "!DB_TRY_LOG!" >> "!DB_LOG!" 2>nul
 del "!DB_TRY_LOG!" >nul 2>&1
 call :fail DATABASE "Banco de dados" "O Windows negou acesso aos arquivos do Grape. Libere a pasta do Grape no antivirus ou reinstale com a mesma conta do Windows usada para abrir o aplicativo." 22
 )
 ping -n 2 -w 1000 127.0.0.1 >nul 2>&1
 )
 )
)
if !DB_OK! EQU 0 (
 type "!DB_TRY_LOG!" >> "!DB_LOG!" 2>nul
 del "!DB_TRY_LOG!" >nul 2>&1
 call :fail DATABASE "MariaDB" "O banco de dados nao aceitou a configuracao inicial. Consulte logs\database-bootstrap.log." 22
)

"%PHP_EXE%" "%PROJECT_DIR%\database\migrate.php" >> "!DB_TRY_LOG!" 2>&1
if !errorlevel! NEQ 0 (
 type "!DB_TRY_LOG!" >> "!DB_LOG!" 2>nul
 del "!DB_TRY_LOG!" >nul 2>&1
 call :fail DATABASE "Banco de dados" "A atualizacao do esquema do banco falhou. Consulte logs\database-bootstrap.log." 23
)

"%PHP_EXE%" "%PROJECT_DIR%\database\healthcheck.php" >> "!DB_TRY_LOG!" 2>&1
if !errorlevel! NEQ 0 (
 type "!DB_TRY_LOG!" >> "!DB_LOG!" 2>nul
 del "!DB_TRY_LOG!" >nul 2>&1
 call :fail DATABASE "Banco de dados" "O banco iniciou, mas a verificacao de leitura falhou. Consulte logs\database-bootstrap.log." 24
)

copy /y "!DB_TRY_LOG!" "!DB_LOG!" >nul 2>&1
if not errorlevel 1 del "!DB_TRY_LOG!" >nul 2>&1

REM ---- IPs de rede ------------------------------------------------------------
set "SHARE_IP="
if defined GRAPE_HOST_IP set "SHARE_IP=%GRAPE_HOST_IP%"
set "BIND_IP="
if defined GRAPE_BIND_IP set "BIND_IP=%GRAPE_BIND_IP%"
set RADMIN_IP=
if not defined RADMIN_IP (
    set "DETECT_IP_FILE=%TEMP%\grape-detect-ip-%RANDOM%.txt"
    "%PHP_EXE%" "%PROJECT_DIR%\bin\detect-network.php" > "!DETECT_IP_FILE!" 2>nul
    if exist "!DETECT_IP_FILE!" set /p RADMIN_IP=<"!DETECT_IP_FILE!"
    if exist "!DETECT_IP_FILE!" del /q "!DETECT_IP_FILE!" >nul 2>&1
)
if not defined RADMIN_IP (
    echo AVISO: nenhum IP compartilhavel encontrado; a sala funcionara apenas neste PC.
    set RADMIN_IP=127.0.0.1
)
if not defined BIND_IP set "BIND_IP=%RADMIN_IP%"
if not defined SHARE_IP set "SHARE_IP=%RADMIN_IP%"
set "RADMIN_IP=%BIND_IP%"
set "GRAPE_HOST_IP=%SHARE_IP%"

REM ---- HTTP (PHP) -------------------------------------------------------------
call :stage SERVICES "Iniciando o servidor web local" "PHP"
start "Grape HTTP (8181)" %HIDDEN% /D "%PROJECT_DIR%" cmd /c ""%PHP_EXE%" -S 127.0.0.1:8181 -t public > "%PROJECT_DIR%\logs\http.log" 2>&1"
set "HTTP_OK=0"
for /l %%n in (1,1,30) do (
    if !HTTP_OK! EQU 0 (
        call :http_ok "http://127.0.0.1:8181/"
        if !errorlevel! EQU 0 set "HTTP_OK=1"
        if !HTTP_OK! EQU 0 ping -n 2 -w 1000 127.0.0.1 >nul 2>&1
    )
)
if !HTTP_OK! EQU 0 call :fail SERVICES "PHP" "O servidor web local nao respondeu em 127.0.0.1:8181. Consulte logs\http.log." 30

REM ---- WebSocket --------------------------------------------------------------
call :stage WEBSOCKET "Iniciando o canal de sinalizacao" "WebSocket"
start "Grape WebSocket (8182)" %HIDDEN% /D "%PROJECT_DIR%" cmd /c ""%PHP_EXE%" server/websocket-server.php > "%PROJECT_DIR%\logs\websocket.log" 2>&1"
set "WS_OK=0"
for /l %%n in (1,1,30) do (
    if !WS_OK! EQU 0 (
        call :port_pid 8182
        if defined PORT_PID set "WS_OK=1"
        if !WS_OK! EQU 0 ping -n 2 -w 1000 127.0.0.1 >nul 2>&1
    )
)
if !WS_OK! EQU 0 call :fail WEBSOCKET "WebSocket" "O canal de sinalizacao nao abriu a porta local 8182. Consulte logs\websocket.log." 40

REM ---- Caddy / HTTPS ----------------------------------------------------------
call :stage HTTPS "Iniciando o acesso seguro HTTPS" "Caddy"
REM O launcher gera um certificado exclusivo deste host, assinado pela CA
REM compartilhada do Grape. Sem esses arquivos (instalacao antiga), usa o TLS
REM interno do Caddy e a CA local, exatamente como antes.
set "CADDY_CONFIG=deploy\Caddyfile.internal"
set "CA_ROOT=%APPDATA%\Caddy\pki\authorities\local\root.crt"
if defined GRAPE_TLS_CERT if exist "%GRAPE_TLS_CERT%" if defined GRAPE_TLS_KEY if exist "%GRAPE_TLS_KEY%" (
    set "CADDY_CONFIG=deploy\Caddyfile"
    set "CA_ROOT=%PROJECT_DIR%\deploy\ca\trust\grape-root.crt"
)
start "Grape HTTPS (Caddy)" %HIDDEN% /D "%PROJECT_DIR%" cmd /c ""%CADDY_EXE%" run --config "%CADDY_CONFIG%" > logs\caddy.log 2>&1"
set "HTTPS_OK=0"
for /l %%n in (1,1,60) do (
    if !HTTPS_OK! EQU 0 (
        call :https_ok "https://localhost:8443/"
        if !errorlevel! EQU 0 set "HTTPS_OK=1"
        if !HTTPS_OK! EQU 0 ping -n 2 -w 1000 127.0.0.1 >nul 2>&1
    )
)
if !HTTPS_OK! EQU 0 call :fail HTTPS "Caddy" "O acesso HTTPS nao respondeu em localhost:8443. Consulte logs\caddy.log." 50

REM ---- Descoberta de salas na rede local --------------------------------------
call :stage DISCOVERY "Procurando salas na rede local" "Descoberta"
start "Grape Discovery" %HIDDEN% /D "%PROJECT_DIR%" cmd /c ""%PHP_EXE%" bin\discovery-server.php > "%PROJECT_DIR%\logs\discovery.log" 2>&1"

REM ---- CA e instalador para convidados ----------------------------------------
call :stage CERTIFICATES "Preparando o certificado de seguranca" "Certificado"
set "CA_OK=0"
for /l %%n in (1,1,45) do (
    if !CA_OK! EQU 0 (
        if exist "%CA_ROOT%" set "CA_OK=1"
        if !CA_OK! EQU 0 ping -n 2 -w 1000 127.0.0.1 >nul 2>&1
    )
)
if !CA_OK! EQU 0 call :fail CERTIFICATES "Certificado" "A raiz confiavel do Grape nao foi encontrada. Consulte logs\caddy.log." 60

if not exist "%PROJECT_DIR%\deploy\ca\dist" mkdir "%PROJECT_DIR%\deploy\ca\dist" >nul 2>&1
copy /Y "%CA_ROOT%" "%PROJECT_DIR%\deploy\ca\dist\caddy-root.crt" >nul 2>&1
REM O certificado publico tambem fica em public/ca.crt para o convidado
REM obter pelo proprio endereco HTTPS da sala, sem expor a chave privada.
copy /Y "%CA_ROOT%" "%PROJECT_DIR%\public\ca.crt" >nul 2>&1
if not exist "%PROJECT_DIR%\deploy\ca\make-guest-installer.bat" call :fail CERTIFICATES "Certificado" "O gerador do instalador para convidados nao foi encontrado. Reinstale o aplicativo." 61
call "%PROJECT_DIR%\deploy\ca\make-guest-installer.bat" > "%PROJECT_DIR%\logs\make-guest-installer.log" 2>&1
if not exist "%PROJECT_DIR%\deploy\ca\dist\install-ca.bat" call :fail CERTIFICATES "Certificado" "O instalador para convidados nao foi gerado. Consulte logs\make-guest-installer.log." 61
for %%A in ("%PROJECT_DIR%\deploy\ca\dist\install-ca.bat") do if %%~zA LSS 500 call :fail CERTIFICATES "Certificado" "O instalador para convidados foi gerado incompleto. Consulte logs\make-guest-installer.log." 61

REM No modo manual mantemos o comportamento historico de confiar na CA. No
REM Grape.exe, o launcher mostra uma confirmacao explicita e grava no usuario.
if not defined GRAPE_LAUNCHER (
    if exist "%PROJECT_DIR%\deploy\ca\install-ca.bat" (
        call "%PROJECT_DIR%\deploy\ca\install-ca.bat" /silent >> "%PROJECT_DIR%\logs\install-ca.log" 2>&1
    )
)

REM Aquece o opcache (duas requisicoes) sem bloquear a abertura.
if exist "%SystemRoot%\System32\curl.exe" (
    "%SystemRoot%\System32\curl.exe" -s -k -o NUL --max-time 8 https://localhost:8443/ >nul 2>&1
    "%SystemRoot%\System32\curl.exe" -s -k -o NUL --max-time 8 https://localhost:8443/ >nul 2>&1
)

call :ready "Servicos prontos" "Grape"
echo.
echo Grape iniciado.
echo   Neste PC:   https://localhost:8443
echo   Convidados: https://%SHARE_IP%:8443
echo   Certificado: deploy\ca\dist\install-ca.bat
echo   Logs: %PROJECT_DIR%\logs
echo.
echo Para parar: rodar bin\stop-host.bat
echo.
if defined GRAPE_HEADLESS (
    ping -t 127.0.0.1 >nul
) else (
    pause
)
exit /b 0

REM ---------------------------------------------------------------------------
REM Sub-rotinas
REM ---------------------------------------------------------------------------
:stage
> "%STATUS_FILE%" (
    echo STAGE=%~1
    echo DETAIL=%~2
    echo COMPONENT=%~3
    echo STATUS=RUNNING
)
exit /b 0

:ready
> "%STATUS_FILE%" (
    echo STAGE=READY
    echo DETAIL=%~1
    echo COMPONENT=%~2
    echo STATUS=READY
)
exit /b 0

:fail
> "%STATUS_FILE%" (
    echo STAGE=%~1
    echo COMPONENT=%~2
    echo DETAIL=%~3
    echo STATUS=FAILED
    echo CODE=%~4
)
echo.
echo [ERRO] %~3
echo Registros: %PROJECT_DIR%\logs
if not defined GRAPE_HEADLESS pause
exit %~4

:port_pid
set "PORT_PID="
for /f "tokens=5" %%A in ('netstat -ano -p tcp ^| findstr /r /c:":%~1 .*LISTENING"') do if not defined PORT_PID set "PORT_PID=%%A"
exit /b 0

:port_name
set "%~2=desconhecido"
for /f "tokens=1 delims=," %%N in ('tasklist /FI "PID eq %~1" /FO CSV /NH 2^>nul') do set "%~2=%%~N"
exit /b 0

:http_ok
if exist "%SystemRoot%\System32\curl.exe" (
    "%SystemRoot%\System32\curl.exe" -s -f -o NUL --max-time 4 %~1 >nul 2>&1
    if not errorlevel 1 exit /b 0
) else (
    powershell -NoProfile -ExecutionPolicy Bypass -Command "try { $r = Invoke-WebRequest -UseBasicParsing -TimeoutSec 4 '%~1'; if ($r.StatusCode -ge 200 -and $r.StatusCode -lt 400) { exit 0 } } catch {}; exit 1" >nul 2>&1
    if not errorlevel 1 exit /b 0
)
exit /b 1

:https_ok
if exist "%SystemRoot%\System32\curl.exe" (
    "%SystemRoot%\System32\curl.exe" -k -s -f -o NUL --max-time 5 %~1 >nul 2>&1
    if not errorlevel 1 exit /b 0
) else (
    powershell -NoProfile -ExecutionPolicy Bypass -Command "try { $r = Invoke-WebRequest -UseBasicParsing -TimeoutSec 5 '%~1'; if ($r.StatusCode -ge 200 -and $r.StatusCode -lt 400) { exit 0 } } catch {}; exit 1" >nul 2>&1
    if not errorlevel 1 exit /b 0
)
exit /b 1
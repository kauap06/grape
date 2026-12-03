# Grape para Windows — build, empacotamento e distribuição

Este documento descreve a versão de desktop do Grape: uma janela nativa C# WinForms com
WebView2 que inicia o servidor PHP/MariaDB/Caddy incluído e abre a aplicação real em
`https://localhost:8443/`. O aplicativo continua sendo PHP; o shell não reimplementa
autenticação, salas, WebRTC, WebSocket ou banco de dados.

Detalhes de operação, portas, configuração e arquitetura estão em
[`docs/REFERENCIA-TECNICA.md`](docs/REFERENCIA-TECNICA.md).

## 1. Tecnologia escolhida

**WebView2 dentro de um shell WinForms C# 5, com runtime WebView2 fixo incluído.**

Motivos:

- preserva a aplicação PHP e o WebRTC sem reescrever a interface;
- fornece janela nativa, ícone, barra de título própria, permissões de câmera/microfone,
  encerramento limpo e execução em segundo plano sem console;
- o runtime WebView2 fixo evita depender do Evergreen instalado na máquina;
- não exige Electron, PHP Desktop, Node.js nem um frontend separado.

O shell usa apenas recursos compatíveis com C# 5 e o compilador `csc.exe` que acompanha o
.NET Framework 4.x do Windows. Não use sintaxe C# 6+ em `build\launcher`.

## 2. Requisitos de build

- Windows 10/11 x64.
- .NET Framework 4.x (o `csc.exe` de `%WINDIR%\Microsoft.NET\Framework64\v4.0.30319`).
- PowerShell 5.1 ou PowerShell 7.
- SDK `Microsoft.Web.WebView2` em `build\vendor\webview2` (já incluído).
- Runtime WebView2 fixo em `runtime\webview2` ou em
  `build\vendor\webview2-runtime\Microsoft.Web.WebView2.FixedVersionRuntime.156.0.4314.58.x64`.
- `portable\php\php.exe`, `portable\php\php.ini` (versionado, com as extensões necessárias) e
  `portable\composer\composer.phar` para o pacote de produção.

O runtime fixo é grande (aprox. 674 MB, 257 arquivos) e domina o tamanho da distribuição.

## 3. Compilar o shell

```powershell
cd C:\Users\kaua\Documents\grape-app
powershell -NoProfile -ExecutionPolicy Bypass -File build\build.ps1
```

Saída: `Grape.exe`, `GrapeUpdater.exe`, as três DLLs do WebView2 e `build\build-info.txt` com os hashes. A versão do shell e do atualizador vem sempre de `VERSION`; o script gera `build\launcher\VersionInfo.cs` e `build\updater\VersionInfo.cs` (não edite esses dois arquivos à mão).

Opções úteis:

```powershell
build\build.ps1 -OutputDir .\build\out-test
build\build.ps1 -SkipIcon
```

## 4. Gerar o pacote portátil

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File build\package.ps1
```

Saída: `dist\Grape`. O script recria a pasta, instala as dependências de produção do
Composer, copia o runtime WebView2 como diretório real (nunca uma junction) e valida
`Grape.exe`, `GrapeUpdater.exe`, `VERSION` + `runtime\webview2\msedgewebview2.exe`.
Se `Grape.exe`/`GrapeUpdater.exe`/DLLs ainda não existirem, ele chama
`build\build.ps1`; se `runtime\webview2` não existir, usa o runtime fixo de
`build\vendor\webview2-runtime`.

O pacote tem aproximadamente 1.630 arquivos / 1,1 GB. Ele inclui `BUILD-INFO.txt` e
`LEIA-ME.txt` em português.

Estrutura principal:

```text
dist\Grape\
  Grape.exe
  GrapeUpdater.exe
  VERSION
  Microsoft.Web.WebView2.Core.dll
  Microsoft.Web.WebView2.WinForms.dll
  WebView2Loader.dll
  runtime\webview2\
  portable\php\
  portable\mariadb\
  portable\caddy\
  bin\start-host.bat, bin\stop-host.bat
  public\, server\, src\, database\, config\, vendor\
  deploy\Caddyfile, deploy\ca\
  data\sessions\, logs\
```

Ficam de fora, de propósito: `config\local.php`, `portable\mariadb\data`, `data\webview2`,
sessões, logs e arquivos de desenvolvimento/teste. Eles são criados na primeira execução;
por isso a pasta precisa ser gravável. O conteúdo de `deploy\ca\dist` (certificado e
instalador) é regenerado a partir do CA local desta máquina na primeira execução.

## 5. Executável único (self-extracting)

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File build\pack-single.ps1 -Version 1.0.12
```

Saída: `dist\Grape.exe` (aprox. 436 MB) e `dist\Grape.txt` com versão, tamanho e SHA-256.

Como funciona:

1. O ZIP do pacote é anexado **depois** do executável PE do stub.
2. Um rodapé de 32 bytes guarda versão ASCII, tamanho do ZIP e o marcador `GRAPESF1`.
3. Na primeira execução (ou quando a versão muda), o stub valida os arquivos
   obrigatórios, extrai para `%LOCALAPPDATA%\Grape\app` com progresso e inicia
   o `Grape.exe` interno.
4. Nas próximas execuções, o marcador `.payload-version` faz o stub abrir direto
   sem reextrair. Se o marcador existir mas faltar um arquivo obrigatório, o stub
   extrai novamente.
5. Durante a extração, `.payload-extracting` fica na pasta. Se o processo for
   interrompido, a próxima execução refaz a extração em vez de abrir uma
   instalação incompleta.
6. Um mutex evita duas extrações simultâneas e duas instâncias do aplicativo.

Arquivos preservados durante uma atualização:

- `config\local.php`
- `data\*`
- `logs\*`
- `portable\mariadb\data\*`
- `deploy\ca\dist\*`

Assim, atualizar o `.exe` não apaga perfil, salas, banco, logs nem o certificado local.
Arquivos do aplicativo (PHP, JS, CSS, binários) são substituídos pela nova versão.

### Atualizações do executável único

Sempre incremente `VERSION` antes de gerar um `.exe` com mudanças. Com a mesma versão, o
stub considera a extração atual válida e não substitui arquivos. O executável único também
funciona como primeira instalação, mas não é o formato recomendado para atualizações
automáticas: para receber atualizações sem baixar nada manualmente, instale o
`GrapeSetup-<versão>.exe` uma vez. O stub nunca extrai um payload mais antigo por cima de
uma instalação mais nova quando `.payload-version` já é maior.

## 6. Instalador e atualizações automáticas

O instalador recomendado é gerado com Inno Setup 6:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File build\installer.ps1
```

Saída: `dist\GrapeSetup-<versão>.exe`, `dist\GrapeSetup-<versão>.txt`,
`dist\release-<versão>\latest.json` e `latest.json.sig`. O script usa `VERSION`, o pacote
`dist\Grape` e o compilador em
`%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe` (ou nos caminhos padrão de instalação).
O instalador é por usuário (`PrivilegesRequired=lowest`), instala em
`%LOCALAPPDATA%\Grape\app` e preserva `config\local.php`, `data`, `logs`,
`portable\mariadb\data` e o certificado local. Ele inclui o `GrapeUpdater.exe`.

O manifesto é gerado automaticamente ao final da compilação usando
`%USERPROFILE%\.grape-update\private-key.xml`. Para usar outra chave, passe
`-ReleaseSigningKey`; para gerar a release com outra tag, passe `-ReleaseTag`. Se a chave
não existir, a compilação falha; use `-SkipReleaseManifest` apenas para builds sem
assinatura. A tag padrão encurta o patch zero
(`1.1.0` vira `v1.1`; `1.0.12` vira `v1.0.12`). Envie o instalador, `latest.json` e
`latest.json.sig` juntos na release do GitHub. O prefixo `v` é opcional, mas a tag do manifesto deve ser exatamente a mesma da release.

### Como a atualização funciona

1. Ao abrir, o launcher consulta a release estável mais recente em
   `api.github.com/repos/kauap06/grape/releases/latest` em segundo plano. A janela e os
   serviços não esperam essa consulta.
2. O launcher valida a release, baixa `latest.json` e `latest.json.sig`, confere a
   assinatura RSA/SHA-256 com a chave pública embutida e compara as versões como números
   (sem comparação de texto).
3. Se houver versão nova, baixa `GrapeSetup-<versão>.exe` para
   `%LOCALAPPDATA%\Grape\updates\cache`, com retomada por `.part`, até três tentativas,
   verificação de espaço em disco, tamanho e SHA-256. Se a API falhar, tenta o manifesto
   estático assinado da release; se a assinatura for inválida, cancela (fail closed).
4. O botão **Reiniciar e atualizar** copia o `GrapeUpdater.exe` para
   `updates\runtime`, inicia esse processo **fora do Job Object**, fecha o Grape e entrega
   o instalador. O updater espera o processo pai e as portas 33070/8181/8182/8443, nunca
   encerra processos de terceiros e executa o Inno em modo silencioso:
   `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG=... /DIR=...`.
5. Antes de instalar, o updater confere de novo a assinatura, o SHA-256 e o tamanho do
   instalador; bloqueia downgrade; faz backup do aplicativo (sem `data`, `logs`,
   `portable\mariadb\data`, `config\local.php`) em
   `updates\backup\app-<antiga>-to-<nova>`.
6. Depois de instalar, confere `VERSION` e `Grape.exe`, grava `.payload-version` de forma
   atômica e abre o Grape com `--from-update`. Se a instalação falhar, restaura o backup,
   confere a versão anterior e reabre o Grape; se a restauração também falhar, registra
   `recovery_failed` e mostra o caminho do log.

O estado fica em `updates\update-state.json`; o log detalhado em
`updates\logs\updater.log` e o log do launcher em
`updates\logs\launcher-update.log`. O ambiente de testes pode usar
`GRAPE_UPDATE_DIR` para apontar cache, backup, estado e logs para uma pasta isolada.

### Publicar uma release

1. Defina `VERSION` (por exemplo, `1.0.12`), compile, gere o pacote e o instalador. O
   instalador já cria `dist\release-<versão>\latest.json` e `latest.json.sig`.
2. Crie uma release estável no GitHub com a tag correspondente e anexe o instalador, o
   manifesto e a assinatura **da mesma versão**. Não reutilize o `latest.json` de outra
   release: a tag interna precisa coincidir com a tag da release. Tags com patch zero podem
   ser curtas: `VERSION=1.1.0` usa `v1.1`; versões com patch usam `v1.0.12`. A tag pode ter ou não o prefixo `v`, mas o manifesto precisa usar exatamente a tag publicada.
3. O workflow `.github\workflows\publish-update.yml` também roda em `release: published`
   (ou `workflow_dispatch` com `tag`), baixa o instalador anexado, gera `latest.json` e
   `latest.json.sig` e os anexa à release. Isso permite publicar apenas o instalador e
   deixar o CI criar o manifesto.
4. O segredo `UPDATE_SIGNING_KEY_BASE64` deve conter a chave privada RSA em XML, em
   base64. A chave privada não pode ser commitada. A chave pública correspondente está em
   `build\update-public-key.xml` e embutida no launcher/updater.
5. O workflow só assina um instalador que já esteja anexado à release; ele não compila o
   pacote de 1,1 GB nem o instalador. Gere e anexe o instalador antes de publicar.

`build\release.ps1` também pode ser executado localmente para gerar o manifesto e a
assinatura a partir do instalador. Por padrão, ele usa
`%USERPROFILE%\.grape-update\private-key.xml`; mantenha essa chave fora do repositório.

## 7. Comportamento em execução

1. O shell cria um Job Object com `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
2. Executa `bin\start-host.bat` oculto, com `GRAPE_HEADLESS=1` e `GRAPE_LAUNCHER=1`.
3. O batch inicializa o MariaDB, roda `database\bootstrap.php`, inicia PHP (8181),
   WebSocket (8182) e Caddy (8443).
4. O shell aguarda `https://localhost:8443/`, confere o CA local e abre a janela.
5. Ao fechar, o MariaDB recebe shutdown gracioso, o batch para os serviços e o Job Object
   elimina processos remanescentes.

A janela tem barra de título própria, botões minimizar/maximizar/fechar, tema escuro e
botão de instalar certificado quando necessário. Não abre navegador externo nem console.

## 8. Certificado local (CA)

O Grape usa uma autoridade de certificação compartilhada, não mais a CA interna do
Caddy. A raiz pública fica em `deploy\ca\trust\grape-root.crt`; a chave privada da
raiz fica fora do projeto (`%USERPROFILE%\.grape-ca\private\grape-root-2026.key`).
Cada host gera na inicialização um certificado próprio, assinado pela CA de emissão
(`grape-issuing.pfx`), com SANs para localhost, nome da máquina, loopback, Radmin e
todos os IPs ativos. O Caddy recebe esse certificado por `GRAPE_TLS_CERT` e
`GRAPE_TLS_KEY`.

O shell verifica se a raiz está confiável no usuário ou na máquina e, na primeira
execução, mostra o diálogo **Confiar no certificado do Grape?**.

- **Instalar certificado** executa `deploy\ca\dist\install-ca.bat /silent` (sem
  administrador) e instala a raiz no repositório do usuário atual. A mesma raiz vale
  para qualquer host do Grape.
- **Agora não** salva a recusa e deixa o botão **Instalar certificado** na barra de título.
- O Windows pode exibir sua própria confirmação de segurança; isso é esperado.
- Resultado em `HKCU\Software\Grape\Launcher`.

Para convidados, envie somente o instalador da raiz (`install-ca.bat`) ou o link
`/ca.crt`; nunca envie o pacote completo do host, que contém o PFX da CA de emissão.
O host precisa do PFX para assinar o próprio certificado; o convidado não.

Se os arquivos da CA compartilhada não existirem em uma instalação antiga, o
`start-host.bat` usa `deploy\Caddyfile.internal` e a CA interna do Caddy como
compatibilidade. O launcher também cai nesse modo se não conseguir gerar o
certificado do host.

Para testar o primeiro uso novamente:

```powershell
reg delete "HKCU\Software\Grape\Launcher" /f
certutil -user -delstore ROOT <impressão-digital>
```

Se o certificado também estiver no repositório da máquina, removê-lo exige administrador.

## 9. Testes e verificação

```powershell
# Smoke test sem abrir janela: inicia os serviços, valida banco/HTTP/HTTPS/WebSocket,
# grava logs e encerra os serviços no final
dist\Grape\Grape.exe --smoke-test

# Abrir sem o diálogo de CA (útil em máquina já confiável)
dist\Grape\Grape.exe --no-prompt

# Conferir versão/hash do executável único
Get-Content dist\Grape.txt
Get-FileHash dist\Grape.exe -Algorithm SHA256

# Conferir o instalador e o pacote
Get-Content dist\GrapeSetup-1.0.12.txt
Get-FileHash dist\GrapeSetup-1.0.12.exe -Algorithm SHA256
```

O smoke test grava `logs\launcher-smoke.txt` com `HTTPS ready`, estado do certificado e
`Smoke test: PASS` ou `FAIL`.

Verificações feitas nesta versão:

- compilação C# 5 x64 com o `csc.exe` do Windows;
- pacote limpo inicia sem `config\local.php` e sem banco, cria os dois e serve a página;
- primeiro uso do executável único extrai e inicia; segunda abertura usa o caminho rápido;
- lista de dispositivos com câmeras, microfones e alto-falantes, nomes reais, atualização
  ao conectar/desconectar e seleção de preferidos;
- câmera/microfone em sala, troca de dispositivo com fallback quando o aparelho falha;
- alto-falante preferido aplicado a áudio remoto via `setSinkId`;
- sala, chat, entrada/saída, perfil e compartilhamento de tela;
- encerramento limpo e liberação das portas 33070/8181/8182/8443;
- interface em PT-BR, inclusive diálogos e mensagens de erro do shell;
- HTTP/2, compressão e cache de assets no Caddy; WebSocket e WebRTC preservados;
- ciclo real de atualização com um instalador Inno assinado: 1.0.11 → 1.0.12, preservação
  de `config\local.php`, `data` e `logs`, backup e `.payload-version`;
- rollback com instalador defeituoso: restauração da versão anterior, estado `failed` e
  aplicativo reaberto;
- assinatura adulterada: atualizador recusa antes de qualquer backup ou instalação.

## 10. Limitações e avisos

- Nem o `Grape.exe` nem o instalador têm assinatura Authenticode. O SmartScreen pode
  avisar; verifique a origem e use **Mais informações → Executar assim mesmo**. O
  manifesto de atualização é assinado separadamente com RSA/SHA-256, o que protege a
  integridade do instalador baixado, mas não substitui a assinatura do executável.
- O Firewall do Windows pode pedir permissão para `caddy.exe`. Sem liberar a rede privada,
  convidados remotos não conectam; o uso local continua funcionando.
- O primeiro uso do `.exe` único é mais lento porque extrai ~1,1 GB. Os seguintes abrem
  direto. O instalador recomendado também instala ~1,1 GB.
- Uma instalação antiga que não tenha `GrapeUpdater.exe` não consegue se atualizar
  sozinha; ela precisa receber uma vez o instalador novo. A partir daí, as atualizações
  seguintes são automáticas.
- O backup do atualizador ocupa o tamanho do aplicativo (sem `data`, `logs` e banco) e
  fica em `updates\backup`. Ele não é apagado automaticamente; depois de algumas
  atualizações, remova manualmente as pastas antigas se precisar liberar espaço.
- `.NET Framework 4.x` é necessário; ele já vem no Windows 10/11 suportado. Não é preciso
  instalar PHP, MariaDB, Caddy, Composer ou WebView2.
- Não mova o `Grape.exe` único para uma pasta somente leitura; ele grava em
  `%LOCALAPPDATA%\Grape`.

## 11. Git e organização

Comite o código-fonte, `bin\`, `deploy\`, scripts de build, documentação e os runtimes
portáteis necessários para o build. O `package.ps1` compila o shell automaticamente se
`Grape.exe`, `GrapeUpdater.exe` e as DLLs ainda não existirem e usa o runtime fixo de
`build\vendor\webview2-runtime` quando `runtime\webview2` não estiver presente.

Não comite:

```text
dist\
Grape.exe
GrapeUpdater.exe
build\launcher\VersionInfo.cs
build\updater\VersionInfo.cs
build\sfx-payload.zip
build\bootstrap\GrapeBootstrap.exe
build\out-test\
build\sfx-test\
build\vendor\*.cab
config\local.php
portable\mariadb\data\
portable\php\opcache\
portable\php\conf.d\
data\webview2\
logs\*.log
runtime\webview2\   (junction de desenvolvimento)
```

O `portable\php\php.ini` **é versionado**: ele contém as extensões necessárias e não tem
caminho absoluto. Os placeholders `logs\.gitkeep` e `data\sessions\.gitkeep` mantêm as
pastas graváveis no clone.

### Tamanho do repositório

O runtime fixo do WebView2 contém `msedge.dll` com cerca de 355 MB, acima do limite de
100 MB por arquivo do GitHub. Para publicar no GitHub, use Git LFS para esse arquivo ou
hospede o repositório em um servidor que aceite arquivos grandes. O `dist\` e o banco
local não entram no commit.

Os caminhos mais importantes:

```text
build\build.ps1              compila o shell e o atualizador
build\package.ps1            gera dist\Grape
build\installer.ps1          gera o instalador e o manifesto assinado da release
build\pack-single.ps1        gera dist\Grape.exe
build\release.ps1            helper: assina latest.json e latest.json.sig
build\shared\UpdateProtocol.cs protocolo, chave pública, manifesto e estado
build\launcher\Updates.cs    consulta, download, cache e lançamento do updater
build\launcher\UpdateToast.cs notificação de progresso/pronto/falha
build\updater\Updater.cs     validação, backup, instalação e rollback
build\updater\UpdaterForm.cs janela do atualizador
build\bootstrap\Bootstrap.cs stub de extração
build\launcher\MainForm.cs   janela, WebView2 e barra de título
build\launcher\Dialogs.cs    diálogos de certificado e progresso
build\launcher\Launcher.cs   serviços, CA, estado e smoke test
```

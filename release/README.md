# Grape 3.0.0

Grape é um aplicativo desktop nativo para Windows que hospeda salas de voz, vídeo,
compartilhamento de tela e chat diretamente no computador do anfitrião. Esta versão
substitui o servidor PHP/XAMPP/MariaDB/Caddy por um único executável Rust com interface
WebView2. Não há servidor de sinalização na nuvem, banco de dados central nem Docker:
o anfitrião serve a interface e os sinais WebRTC, e os convidados se conectam ao IPv4
dele na Radmin VPN (ou na rede local).

## Requisitos

- Windows 10/11 de 64 bits.
- Microsoft Edge WebView2 Evergreen. Windows 11 já inclui; no Windows 10 o instalador
  do Grape tenta baixar o runtime quando necessário.
- Radmin VPN instalado e conectado nos computadores que não estão na mesma LAN.
- Firewall do Windows liberando as conexões de entrada do Grape: TCP 8443 e UDP 45873.

## Instalação

1. Execute `Grape_3.0.0_x64-setup.exe`.
2. O instalador NSIS instala somente para o usuário atual, sem exigir administrador.
3. Abra o Grape pelo atalho criado.

O executável não tem assinatura comercial. O Windows SmartScreen pode pedir confirmação
na primeira execução; verifique o SHA-256 publicado em `SHA256SUMS.txt` antes de liberar.
O hash refere-se aos arquivos da pasta `release/`; a cópia instalada pelo NSIS pode diferir
em poucos bytes de metadados de pacote.

Na primeira inicialização o Grape cria uma CA local (`Grape Root CA`) e a instala no
repositório de certificados do usuário atual. Isso permite que o WebView2 abra
`https://localhost:8443` sem aviso e libere câmera, microfone e captura de tela.

## Usar com Radmin VPN

1. Conecte todos os participantes à mesma rede Radmin VPN. Conecte a Radmin **antes**
   de abrir o Grape, para que o certificado HTTPS inclua o IPv4 atual.
2. No computador anfitrião, abra o Grape e confirme em **Configurações > Rede do anfitrião**
   que o adaptador **Famatech Radmin VPN** foi selecionado. O Grape prefere esse adaptador
   automaticamente e mostra o endereço que será usado no convite.
3. Crie a sala. O código tem o formato `G...` e o convite é
   `https://<ip-do-anfitrião>:8443/room.php?code=<código>`.
4. No convidado, escolha uma das opções:
   - instalar o Grape no próprio PC e entrar com o código; ou
   - abrir o link do convite no navegador, desde que consiga alcançar o IPv4 Radmin do anfitrião.
5. Na primeira visita de um convidado, o navegador avisa que a CA do anfitrião não é
   confiável. Prossiga para a página do anfitrião, abra **Configurações > Certificado** e
   clique em **Baixar**. Execute `install-ca.bat` baixado (ele instala a CA somente no
   usuário atual), feche e reabra o navegador e volte ao convite. O anfitrião também pode
   enviar o arquivo `install-ca.bat` gerado em `%LOCALAPPDATA%\GrapeData\certs\`.
6. Aceite o acesso a microfone/câmera quando o navegador perguntar.

Sem confiar na CA do anfitrião, o navegador pode bloquear câmera e microfone mesmo que a
página abra. O Grape não ignora a validação TLS da interface. A única exceção deliberada
é a sonda de alcance usada na descoberta de salas, que replica o comportamento do projeto
PHP original e não é usada para carregar a interface.

### Rede local

Sem Radmin, o mesmo fluxo funciona na LAN. Se houver mais de um adaptador, escolha
manualmente no painel do anfitrião o endereço correto antes de criar a sala.

## Compartilhamento de tela

O anfitrião compartilha a tela pelo próprio navegador: o botão **Transmitir** abre o
seletor do Windows (`getDisplayMedia`) e a faixa de vídeo entra na **mesma conexão
WebRTC** da câmera, como qualquer outro vídeo. Nada é capturado em Rust, então o
compartilhamento sai com o encoder do próprio WebView (H.264 de hardware quando há,
VP8/VP9 como alternativa). O botão do navegador e a barra do Windows também encerram a
transmissão, e o Grape avisa quando isso acontece.

Para a janela do Grape não se espelhar dentro da própria transmissão, ela é marcada
com `WDA_EXCLUDEFROMCAPTURE` (`SetWindowDisplayAffinity`) enquanto a tela está no ar:
o Windows desenha a janela na tela, mas nenhuma captura a vê. Ao encerrar a transmissão
a janela volta ao normal. O pedido chega por `POST /api/window/capture.php`, que só
aceita chamadas da própria máquina.

Resolução e FPS vêm do seletor do Windows; a taxa de bits é negociada pelo WebRTC de
acordo com a rede, então não há mais painel de codec nem de codificador.
## Onde ficam os dados

Por padrão, em `%LOCALAPPDATA%\GrapeData`:

```
GrapeData\
  config.json          preferências de rede e porta
  preferences.json     perfil, dispositivos e preferências da interface
  sessions.json        sessões locais (expiram em 2 horas)
  discovery-state.json estado da descoberta UDP
  certs\
    grape-root.crt     certificado da CA do anfitrião
    grape-root.cer     cópia DER
    grape-root.key     chave privada da CA (não compartilhe)
    ca-meta.json       metadados da CA
    server.crt         certificado do servidor
    server.key         chave do servidor
    install-ca.bat     instalador de um clique para convidados
  webview\             cache do WebView2
```

O programa é instalado em `%LOCALAPPDATA%\Grape` (instalação por usuário, sem admin).
Desinstalar o programa não apaga `GrapeData`. Para remover também os dados, feche o Grape
e apague essa pasta manualmente.

## Linha de comando (diagnóstico)

```
grape.exe [--server-only] [--no-ca-install] [--data-dir <pasta>]
          [--bind <ipv4>] [--port <porta>]
```

- `--server-only`: sobe somente o servidor HTTPS, sem abrir a janela Tauri. Útil para
  testes automatizados e diagnóstico.
- `--no-ca-install`: não tenta instalar a CA no repositório do usuário.
- `--data-dir`: usa uma pasta de dados alternativa.
- `--port`: porta HTTPS alternativa para diagnóstico. Os códigos de convite continuam
  assumindo 8443; não use essa opção em uso normal.

## Compilar

Pré-requisitos: Rust estável, target `x86_64-pc-windows-msvc`, Visual Studio Build Tools
com C++ e Windows SDK, Node.js (apenas para o CLI do Tauri) e o CLI `cargo-tauri` 2.x.

```powershell
rustup target add x86_64-pc-windows-msvc
cargo install tauri-cli --version '^2' --locked

# executável
cargo build --release --target x86_64-pc-windows-msvc

# instalador NSIS (sem assinatura)
cargo tauri bundle --target x86_64-pc-windows-msvc --bundles nsis --no-sign
```

Os artefatos ficam em:

```
target\x86_64-pc-windows-msvc\release\grape.exe
target\x86_64-pc-windows-msvc\release\bundle\nsis\Grape_3.0.0_x64-setup.exe
```

Neste ambiente de desenvolvimento não havia Visual Studio instalado. O build reprodutível
foi feito com `cargo-xwin` e LLVM 23 (clang-cl/lld-link):

```powershell
$env:PATH='C:\Users\kaua\grape-tools\bin;C:\Users\kaua\grape-tools\cargo-xwin;' +
            'C:\Users\kaua\grape-tools\llvm\LLVM\bin;' + $env:Path
cargo xwin build --release --target x86_64-pc-windows-msvc --xwin-arch x86_64
cargo tauri bundle --target x86_64-pc-windows-msvc --bundles nsis --no-sign --ci
```

## Testes

Os testes de integração abrem o `grape.exe` real em `--server-only`, validam a cadeia
TLS com a CA gerada, usam cookies + CSRF e conectam dois WebSockets para chat e sinalização
WebRTC. Veja `TESTING.md` e `MIGRATION_REPORT.md`.

```powershell
# com a cadeia MSVC nativa
cargo test --target x86_64-pc-windows-msvc --test e2e

# neste ambiente (cargo-xwin usa wine como runner no test; execute o binário direto)
cargo xwin test --target x86_64-pc-windows-msvc --xwin-arch x86_64 --test e2e --no-run
# depois execute target\x86_64-pc-windows-msvc\debug\deps\e2e-*.exe --nocapture
```

## Limitações conhecidas

- Os testes com duas máquinas físicas na Radmin VPN não puderam ser executados neste
  ambiente. O fluxo de rede Radmin foi validado apenas no próprio PC; o compartilhamento
  de tela foi validado ponta a ponta com um convidado na **mesma** máquina, então não há
  alegação de que tela/áudio/vídeo atravessem o firewall de outra máquina.
- Multimonitor: só havia um monitor neste PC. O seletor do Windows permite escolher uma
  tela secundária, mas essa combinação não foi executada aqui.
- O binário e o instalador não são assinados. SmartScreen pode alertar.
- A CA é por anfitrião. Cada convidado precisa confiar na CA do anfitrião uma vez;
  não é possível embutir uma CA fixa no instalador sem centralizar a confiança.
- A descoberta UDP (porta 45873) pode ser bloqueada por firewall ou por redes Radmin que
  filtram broadcast. O convite direto por código/IP continua funcionando.
- O Chromium/curl do Windows pode recusar a CA local por não conseguir consultar revogação
  (Schannel). O WebView2 do Grape e o Edge/Chrome com a CA instalada funcionam; isso é uma
  limitação do cliente, não uma falha de TLS do servidor.
- Só o anfitrião transmite a tela desta máquina. Os convidados entram pelo navegador (ou
  pelo próprio Grape) e apenas recebem o vídeo; compartilhar a tela do convidado é
  intencionalmente desativado em vez de simulado.
- A qualidade da transmissão depende do WebView2/Edge desta máquina: se não houver
  encoder de hardware, o WebRTC codifica a tela em software e o uso de CPU sobe. Não há
  painel para escolher o encoder porque a escolha agora é do navegador.
- Se o IPv4 da Radmin mudar depois que o Grape abriu, feche e reabra o aplicativo para
  renovar o certificado do servidor com o novo endereço.

## Estrutura

```
src\                 backend Rust (HTTP/TLS, salas, sessões, signaling, descoberta)
frontend\            HTML/CSS/JS originais preservados e ajustados
tests\e2e.rs         teste de integração do servidor real
tauri-ui\            página mínima exigida pelo Tauri (a UI real vem do servidor)
capabilities\        permissões da janela Tauri
```
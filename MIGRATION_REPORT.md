# Relatório de migração — Grape 3.0.0

## 1. Resumo

O Grape deixou de ser um aplicativo PHP executado sobre XAMPP/MariaDB/Caddy e passou a
ser um executável Windows nativo escrito em Rust. A interface visual existente foi
preservada e continua sendo carregada de `https://localhost:8443` dentro de uma janela
Tauri/WebView2. O servidor HTTP, HTTPS, WebSocket, as salas, as sessões, as preferências,
a descoberta UDP e a CA local agora vivem no mesmo processo Rust. Não há PHP, Apache,
MariaDB, Caddy, Docker ou serviço externo em tempo de execução.

O modelo de hospedagem também foi mantido: o anfitrião serve a aplicação no próprio PC e
os convidados se conectam diretamente ao IPv4 dele (Radmin VPN ou LAN). Não existe
servidor central de sinalização, banco central ou cadastro de salas.

| Item | Antes | Depois |
|---|---:|---:|
| Servidor web | PHP + Caddy | Rust + axum + rustls |
| Banco | MariaDB | JSON em disco + estado em memória |
| Sinalização | processo PHP separado | WebSocket no mesmo processo |
| Janela | launcher WebView2 + PHP | Tauri 2 + WebView2 |
| Árvore do projeto | ~2,38 GB (inclui runtime/vendor/dist) | executável de 7,45 MiB |
| Instalador | scripts/runtime separados | NSIS de ~2,60 MiB |

## Etapas obrigatórias da migração

| Etapa | Entrega | Estado |
|---:|---|---|
| 1 | Análise do projeto PHP, rotas, banco, UI e fluxo Radmin | Concluída |
| 2 | Fundação Rust/Tauri, configuração, janela e permissões | Concluída |
| 3 | Frontend original integrado ao servidor Rust | Concluída |
| 4 | Backend HTTP/HTTPS, sessões, salas, chat e persistência | Concluída |
| 5 | Sinalização WebRTC no WebSocket | Concluída |
| 6 | Radmin VPN: detecção, seleção do adaptador e convite por IP | Concluída |
| 7 | HTTPS, CA local, confiança no Windows e instalador do convidado | Concluída |
| 8 | Otimização de build e redução de runtime | Concluída |
| 9 | Distribuição Windows com executável e instalador NSIS | Concluída |

## 2. O que foi migrado

- Páginas `index.php` e `room.php`: markup convertido para HTML estático, com os mesmos
  caminhos, classes, textos, ícones, fontes e folhas de estilo.
- APIs HTTP: os nomes `.php` foram mantidos como aliases de compatibilidade (por exemplo
  `/api/rooms/create.php` e `/api/ca-status.php`), mas são atendidos pelo roteador Rust.
- Sessões, cookie `gaming_calls_session`, cookie `grape_pref`, CSRF e validação de origem.
- Criação/entrada/saída de salas, limite de participantes, bloqueio, renomeação, perfil,
  avatar, mute, kick, transferência de anfitrião e mensagens de sistema.
- WebSocket de sinalização: `join`, `leave`, oferta/resposta SDP, candidatos ICE,
  estado de mídia, mute, chat, ping/pong, participantes, administração e reconexão.
- Descoberta de salas por UDP, anúncio e cache de salas remotas, além da sonda de alcance
  que já existia no projeto antigo.
- CA raiz local, certificado do servidor, instalação no repositório do usuário atual,
  download do instalador de CA para convidados e persistência da confiança após reiniciar.
- Preferências de perfil, dispositivos, sons e opções de mídia em JSON.
- Interface de escolha do adaptador do anfitrião, com preferência automática pela Radmin.

## 3. O que foi preservado

- Identidade visual, layout, tipografia, cores, ícones, animações, responsividade e sons.
- HTML/CSS/JS como fonte da interface; não foi adotado framework de front-end nem etapa
  de build para a UI.
- WebRTC: câmera, microfone, tela e reprodução continuam no motor do navegador; o Rust
  troca os sinais. A transmissão de tela usa `getDisplayMedia` do WebView2, como antes da
  migração: o botão **Transmitir** abre o seletor do Windows e a faixa entra na mesma
  conexão WebRTC da câmera, sem peer separado e sem rota `/api/screen/*`.
  Enquanto a transmissão está no ar, `SetWindowDisplayAffinity` marca a janela do Grape
  com `WDA_EXCLUDEFROMCAPTURE`: ela continua visível no monitor, mas não aparece em
  nenhuma captura, então não se espelha dentro da própria transmissão. O pedido vem por
  `POST /api/window/capture.php`, aceito só de `127.0.0.1`.
  O ciclo completo (seletor → faixa na conexão existente → convidado recebendo 1366x768)
  foi validado com um convidado na mesma máquina; entre máquinas não foi testado.
- Formato do código de sala: prefixo `G` + 11 caracteres Base32, com IPv4, nonce e
  checksum. O convite continua usando a porta 8443.
- Porta HTTPS 8443 e porta UDP de descoberta 45873.
- Modelo de convite por IP do anfitrião e código; sem nuvem.
- Fluxo de confiança TLS: a interface não ignora certificado inválido.

## 4. O que foi reescrito

| Área | Implementação Rust |
|---|---|
| Bootstrap/janela | `src/app.rs` — CLI, CA, servidor, Tauri, permissões de mídia |
| Configuração | `src/config.rs` — caminhos, portas, limites, escrita atômica |
| HTTP/HTTPS | `src/server.rs`, `src/http.rs` — TLS, rotas, assets, JSON, cookies |
| Salas | `src/rooms.rs` — armazenamento em memória, códigos, participantes |
| Sessões | `src/sessions.rs` — JSON, expiração, CSRF, debounce de gravação |
| Preferências | `src/preferences.rs` — JSON, limite de tamanho e TTL |
| WebSocket | `src/signaling.rs` — hub, relay, heartbeat, moderação |
| Descoberta | `src/discovery.rs` — anúncio/escuta UDP, cache, sonda |
| Rede | `src/networking.rs` — adaptadores Win32, Radmin, seleção de IPv4 |
| Certificados | `src/security.rs` — rcgen, rustls, CryptoAPI, instalador BAT |
| Utilidades | `src/util.rs` — cookies, validação, escape, JSON seguro |

A implementação não é um emulador do PHP: as regras foram reescritas em Rust e os
formatos JSON foram mantidos para que o JavaScript existente continuasse funcionando.

## 5. Decisões de arquitetura

### Sem servidor central
Cada anfitrião é o servidor. Não há API na nuvem, descoberta central ou banco de salas.
O convite carrega o endereço IPv4 do anfitrião e o código; os convidados abrem a URL do
próprio anfitrião. A Radmin VPN é apenas a rede de transporte.

### WebRTC permanece no WebView
Reimplementar captura, codecs e renderização em Rust não preservaria a experiência e
aumentaria muito o tamanho. O Rust mantém o signaling e o WebView2 mantém o WebRTC,
assim como o navegador do projeto original.

### Salas em memória, persistência apenas do que precisa sobreviver
Salas e participantes são estado de execução. Sessões e preferências sobrevivem em JSON.
Ao reiniciar, salas ativas deixam de existir — o mesmo comportamento esperado para um
servidor local, sem banco. Gravações usam arquivo temporário + rename atômico.

### Rotas `.php` mantidas
O front-end original chama `/api/...php`. Em vez de reescrever dezenas de chamadas e
arriscar regressões, o roteador Rust atende exatamente esses caminhos. Isso é compatibilidade
de contrato, não PHP em execução.

### CA por anfitrião
Uma CA fixa compartilhada entre todas as instalações seria uma chave privada distribuída
com o produto. A CA continua sendo gerada por anfitrião, com validade de 10 anos; o
certificado do servidor é renovado a cada inicialização para incluir os adaptadores atuais.

### Administração restrita ao loopback
Os endpoints que mudam o adaptador do anfitrião e instalam a CA só respondem a
`127.0.0.1`/`::1`. O painel do anfitrião também fica oculto quando a página foi aberta por
um IP remoto. A interface Tauri usa `https://localhost`, portanto tem acesso ao painel;
um convidado não consegue trocar a configuração do host.

### Descoberta tolerante a falhas
UDP é melhor esforço. Se a rede bloquear broadcast, o convite direto continua funcionando.
A sonda de alcance usa verificação TLS desativada de forma deliberada e isolada, herdada
do fluxo PHP; ela não é usada para abrir a interface nem para autenticar usuários.

## 6. Segurança e HTTPS

- TLS 1.2/1.3 via rustls + ring; ALPN HTTP/1.1; handshake com timeout.
- Certificado do servidor com SAN para `localhost`, `127.0.0.1`, `::1`, hostname e todos
  os IPv4 detectados no momento da inicialização.
- CA `CN=Grape Root CA, O=Grape`, 10 anos; chave privada em `GrapeData\certs`, nunca
  incluída no instalador.
- Instalação da CA em `CurrentUser\Root` via CryptoAPI. Não exige administrador.
- Verificação de confiança consulta o repositório do usuário; depois da instalação, o
  WebView2 abre a interface sem aviso.
- Convidados podem baixar `/install-ca.bat`, um arquivo único com a CA em base64 e
  `certutil -user -addstore -f ROOT`; o arquivo é gerado pelo anfitrião e não contém a
  chave privada.
- CSRF obrigatório em POST, cookie de sessão `HttpOnly`, `SameSite=Strict`, validação de
  origem no WebSocket, limite de corpo e limite de mensagem WebSocket.
- CSP da página, `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy` e
  `Permissions-Policy` preservados.

## 7. Desempenho e distribuição

Medições desta máquina (Windows, build release `opt-level="s"`, LTO thin, strip):

| Métrica | Valor |
|---|---:|
| Executável | 7.814.144 bytes (7,45 MiB) |
| Instalador NSIS | ~2,60 MiB |
| Working set do processo Grape com a UI aberta | ~24,5 MB |
| Memória privada | ~6,3 MB |
| Threads | ~15 |
| CPU acumulada após ~12 s ocioso | ~0,41 s |
| Tempo até a janela `Grape` ficar visível (UI em cache) | 0,28 s |
| WebView2 (8 processos auxiliares, ocioso) | ~391 MB de working set somado |
| Build release final | 2 min 54 s |

O WebView2 cria processos auxiliares próprios (GPU/renderer); o total de RAM do conjunto
é maior que o working set do processo principal. Ainda assim, não há PHP, banco ou Caddy
residentes. O instalador inclui o executável; o WebView2 é um componente do Windows ou
instalado pelo bootstrapper oficial, e não há runtime PHP nem MariaDB.

## 8. Testes realizados

### Automatizado
`tests/e2e.rs` inicia o binário real com `--server-only`, valida a cadeia TLS usando a CA
gerada, mantém cookies de sessão e preferência, exige CSRF e cobre:

- página inicial e `room.php` sem placeholders de template;
- status da CA, download do instalador de CA;
- preferências;
- criação, entrada, limite, bloqueio, renomeação e status de sala;
- dois WebSockets, entrada de anfitrião/convidado, chat, oferta/resposta SDP;
- kick, participante saindo, contagem de participantes e reset.

Resultado: `1 passed; 0 failed` em 5,5 s.

### Manual (uma máquina)
- Instalador NSIS silencioso, execução do executável instalado, servidor HTTPS e
  desinstalação: aprovados.
- Inicialização normal da janela Tauri/WebView2: aprovada.
- Instalação automática da CA e status `installed=true` no usuário atual: aprovados.
- Página aberta por `https://26.22.182.86:8443`: carregou com a CA confiável.
- Painel remoto de certificado: mostra **Certificado do host**, botão **Baixar** e
  esconde instalação local; painel de rede do anfitrião fica oculto e não faz requisições.
- Duas sessões de navegador na mesma máquina: sala, contagem de participantes e chat
  funcionaram; o convite Radmin foi servido no endereço 26.22.182.86.

### Não executado
- Duas máquinas físicas distintas através da Radmin VPN.
- Áudio e vídeo reais entre máquinas.
- Compartilhamento de tela recebido por um convidado em **outra** máquina (na mesma
  máquina foi validado ponta a ponta) e multimonitor.
- Permissão de câmera/microfone no WebView2 com hardware real neste ambiente de teste.
- Descoberta UDP entre máquinas.

Consulte `TESTING.md` para os 12 cenários e o resultado honesto de cada um.

## 9. Limitações e riscos conhecidos

1. **Sem teste multi-máquina real**: o encaminhamento de mídia WebRTC não pode ser
   declarado funcional entre dois PCs apenas com os testes locais. A sinalização e o
   servidor foram testados; a captura/renderização real depende do WebView2 e da rede.
2. **Sem assinatura de código**: SmartScreen pode alertar. O SHA-256 está publicado.
3. **CA por host**: o convidado precisa confiar na CA do anfitrião. Isso é intencional;
   não há como distribuir uma CA global sem centralizar confiança.
4. **Aviso de certificado na primeira visita**: o navegador do convidado bloqueia a página
   até que ele aceite a exceção e instale a CA. O aplicativo não contorna essa proteção.
5. **Schannel/revogação**: curl/Chromium usando Schannel podem recusar a CA local por
   `CRYPT_E_NO_REVOCATION_CHECK`; Edge/WebView2 e Chrome com a CA instalada abrem. Isso
   não indica falha no servidor TLS.
6. **Firewall/Radmin**: TCP 8443 e UDP 45873 precisam ser permitidos. Redes Radmin que
   filtram broadcast impedem a descoberta automática, mas não o convite direto.
7. **Porta fixa**: os códigos de convite e links assumem 8443. `--port` existe para
   diagnóstico e não deve ser usado para convites normais.
8. **IP da Radmin após abrir o app**: o certificado do servidor é emitido na inicialização.
   Se o IPv4 da Radmin mudar, reinicie o Grape para renovar o SAN do certificado.
9. **Dados não são apagados na desinstalação**: ficam em `%LOCALAPPDATA%\GrapeData`.

## 10. Como compilar e executar

### Instalação a partir do artefato pronto
```powershell
# na pasta release/
.\Grape_3.0.0_x64-setup.exe
# ou, sem instalador:
.\grape.exe
```

### Build nativo (Visual Studio Build Tools)
```powershell
rustup target add x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc
cargo tauri bundle --target x86_64-pc-windows-msvc --bundles nsis --no-sign
```

O build com `cargo-xwin` emite avisos `LNK4099` porque o cache do CRT não inclui os PDBs
originais da Microsoft. É um aviso do linker sobre depuração, não do código; `cargo clippy`
terminou sem avisos. Um build com Visual Studio Build Tools instalado não usa esse cache.

### Build usado neste ambiente (LLVM + cargo-xwin, sem Visual Studio)
```powershell
$env:PATH='C:\Users\kaua\grape-tools\bin;C:\Users\kaua\grape-tools\cargo-xwin;C:\Users\kaua\grape-tools\llvm\LLVM\bin;' + $env:Path
cargo xwin build --release --target x86_64-pc-windows-msvc --xwin-arch x86_64
cargo tauri bundle --target x86_64-pc-windows-msvc --bundles nsis --no-sign --ci
```

### Executar em diagnóstico
```powershell
.\grape.exe --server-only --no-ca-install --data-dir .\dados --port 8443
# interface: https://localhost:8443
```

### Teste automatizado
```powershell
cargo test --target x86_64-pc-windows-msvc --test e2e
# com cargo-xwin, execute o .exe gerado por --no-run diretamente, pois o runner wine
# não existe neste Windows.
```

## 11. Mapa de arquivos

```
src/app.rs            inicialização, Tauri, CLI
src/http.rs           rotas, cookies/CSRF, assets, JSON
src/server.rs         listener TLS e hyper
src/signaling.rs      WebSocket/hub/salas em tempo real
src/rooms.rs          salas e códigos de convite
src/security.rs       CA, rustls, confiança Windows
src/discovery.rs      UDP e cache de salas
src/networking.rs     adaptadores/Win32/Radmin
src/sessions.rs       sessões em JSON
src/preferences.rs    preferências em JSON
frontend/             UI preservada
tests/e2e.rs          integração ponta a ponta
```

## 12. Conclusão

A migração removeu as dependências de PHP, XAMPP, MariaDB e Caddy, preservou a interface e
o modelo Radmin direto, e entregou um executável + instalador NSIS prontos. Os fluxos de
HTTP/HTTPS, salas, chat e sinalização foram verificados localmente. Os cenários que exigem
duas máquinas, hardware de mídia e uma rede Radmin real permanecem explicitamente não
testados e não são apresentados como funcionais neste relatório.
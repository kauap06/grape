# Testes â€” Grape 3.0.0

Data dos testes: 06/12/2026.

> **Aviso de honestidade:** os 12 cenÃ¡rios solicitados foram definidos para duas mÃ¡quinas
> Windows reais conectadas pela Radmin VPN. Neste ambiente havia **apenas uma mÃ¡quina**
> fÃ­sica disponÃ­vel. Portanto, nenhum cenÃ¡rio de Ã¡udio/vÃ­deo/tela entre dois PCs foi
> executado. Os resultados abaixo distinguem claramente o que foi validado localmente do
> que permanece nÃ£o testado. NÃ£o hÃ¡ afirmaÃ§Ã£o de que os itens marcados como nÃ£o executados
> funcionem entre mÃ¡quinas.

## Ambiente

| Item | Valor |
|---|---|
| Sistema | Windows 10 Pro 22H2, build 19045, x64 |
| CPU | Intel Core i5-10210U, 4 nÃºcleos / 8 threads |
| RAM | 19,8 GB |
| Rede | Radmin VPN, adaptador `26.22.182.86/8`; Wi-Fi `192.168.15.6/24` |
| Navegador de teste | Chromium/Edge com a CA local instalada |
| ExecutÃ¡vel | 10.411.520 bytes, SHA-256 `9B65833CED23959721BBF1BF2675B05CED5565A9FD57A7BB748B895E7C94F997` |
| Instalador | 3.517.843 bytes, SHA-256 `B1371ED27DEE094314B9367E3CDB7280BCCFBAB0F7A037D042E105C11A9B1573` |

ObservaÃ§Ã£o: esses hashes correspondem aos artefatos gerados nesta mÃ¡quina. O hash do
executÃ¡vel pode mudar se o Tauri aplicar metadados de pacote novamente; confira sempre
`SHA256SUMS.txt` na pasta `release/`.

## Resultado resumido

| # | CenÃ¡rio | Resultado |
|---:|---|---|
| 1 | InstalaÃ§Ã£o NSIS, atalho e desinstalaÃ§Ã£o | **Aprovado localmente** |
| 2 | Primeira execuÃ§Ã£o, CA/HTTPS e persistÃªncia da confianÃ§a | **Aprovado localmente** |
| 3 | AnfitriÃ£o cria sala e recebe cÃ³digo/convite | **Aprovado localmente** |
| 4 | Convidado entra por cÃ³digo | **Aprovado localmente** (duas sessÃµes no mesmo PC) |
| 5 | Convidado entra pelo link Radmin | **Parcial** â€” URL servida no prÃ³prio PC; nÃ£o testada em outro PC |
| 6 | Ãudio bidirecional | **NÃ£o executado** |
| 7 | VÃ­deo bidirecional | **NÃ£o executado** |
| 8 | Compartilhamento de tela | **Aprovado localmente, ponta a ponta** â€” `getDisplayMedia` do WebView2, quadro da tela recebido por um convidado na mesma mÃ¡quina; entre mÃ¡quinas nÃ£o testado |
| 9 | Chat entre anfitriÃ£o e convidado | **Aprovado localmente** (WebSocket real) |
| 10 | Silenciar/expulsar participante | **Parcial** â€” kick automatizado; mute nÃ£o testado pela UI |
| 11 | Bloquear sala / limite de participantes | **Aprovado localmente** |
| 12 | Renomear, transferir anfitriÃ£o e reconectar | **Parcial** â€” renomear testado; transferÃªncia/reconexÃ£o nÃ£o |

## Detalhes dos 12 cenÃ¡rios

### 1. InstalaÃ§Ã£o e desinstalaÃ§Ã£o â€” aprovado localmente

Executado em 06/12/2026:

```powershell
.\Grape_3.0.0_x64-setup.exe /S /D=C:\Users\kaua\Documents\grape-rust\.finaltest
```

- O instalador retornou 0 e criou `grape.exe` + `uninstall.exe`.
- O executÃ¡vel instalado abriu a janela Tauri e carregou a UI.
- O desinstalador silencioso retornou 0, removeu `grape.exe` e a chave de desinstalaÃ§Ã£o.
- A pasta de dados `%LOCALAPPDATA%\GrapeData` permaneceu, como projetado.
- O caminho padrÃ£o para o usuÃ¡rio atual Ã© `%LOCALAPPDATA%\Grape`; os dados ficam em
  pasta separada `%LOCALAPPDATA%\GrapeData` para nÃ£o serem apagados na desinstalaÃ§Ã£o.

Ressalva: o binÃ¡rio nÃ£o Ã© assinado. Em outra mÃ¡quina, SmartScreen pode mostrar um aviso.

### 2. Primeira execuÃ§Ã£o, CA/HTTPS e persistÃªncia â€” aprovado localmente

- A primeira execuÃ§Ã£o gerou a CA `Grape Root CA` e o certificado do servidor.
- A CA foi instalada no repositÃ³rio `CurrentUser\Root` sem pedir administrador.
- `GET https://127.0.0.1:8443/api/ca-status.php` retornou `installed: true`,
  `stores: ["usuÃ¡rio atual"]` e o thumbprint da CA.
- A pÃ¡gina inicial e `room.php` carregaram sem aviso de certificado no WebView2.
- O instalador de CA para convidados (`install-ca.bat`) foi baixado e executado com
  `/silent`; retornou 0 e o certificado apareceu em `certutil -user -store Root`.
- ApÃ³s fechar e reabrir o Grape, o status continuou `installed: true`; a confianÃ§a
  persistiu no repositÃ³rio do usuÃ¡rio.

### 3. Criar sala â€” aprovado localmente

Teste automatizado e UI real:

- `POST /api/rooms/create.php` com CSRF e sessÃ£o vÃ¡lidos criou a sala.
- A resposta contÃ©m `invite_code` com prefixo `G`, `participant_count` e dados da sala.
- A UI redirecionou para `room.php?code=...`.
- O convite foi montado com o IPv4 Radmin selecionado (`26.22.182.86`) e a porta 8443.

### 4. Entrar por cÃ³digo â€” aprovado localmente

- Duas sessÃµes de navegador no mesmo PC entraram com o mesmo cÃ³digo.
- O servidor recusou entrada sem sessÃ£o/CSRF e recusou sala cheia.
- Dois WebSockets reais fizeram `join`; o hub retornou a lista de participantes e os
  eventos de entrada/saÃ­da.
- O convidado apareceu na sala e a contagem foi atualizada.

### 5. Link Radmin â€” parcial

- `https://26.22.182.86:8443/` e `https://26.22.182.86:8443/room.php?code=...` foram
  servidos corretamente a partir do prÃ³prio PC.
- A pÃ¡gina remota escondeu o painel de rede do anfitriÃ£o.
- O painel de certificado remoto mostrou **Certificado do host**, o botÃ£o **Baixar** e a
  dica de instalaÃ§Ã£o; **Conferir/Instalar** e os caminhos locais ficaram ocultos.
- `/api/host/networks.php` respondeu 403 quando acessado pelo IP Radmin.
- **NÃ£o foi possÃ­vel** abrir o convite de outro computador; portanto, nÃ£o se afirma que a
  conexÃ£o atravesse a Radmin VPN nem que o firewall de outra mÃ¡quina permita a entrada.

### 6. Ãudio bidirecional â€” nÃ£o executado

O Chromium headless usado no ambiente negou `getUserMedia` com
`NotAllowedError: Permission denied`, e nÃ£o havia uma segunda mÃ¡quina com microfone.
O cÃ³digo de sinalizaÃ§Ã£o de Ã¡udio/mute foi exercitado apenas como mensagens WebSocket, nÃ£o
com captura e reproduÃ§Ã£o reais.

### 7. VÃ­deo bidirecional â€” nÃ£o executado

Mesmo bloqueio de permissÃ£o de cÃ¢mera do item 6. Nenhuma conclusÃ£o sobre vÃ­deo real entre
mÃ¡quinas pode ser tirada dos testes feitos.

### 8. Compartilhamento de tela â€” pela web (volta ao caminho do navegador)

A captura nativa (Windows Graphics Capture + Media Foundation) foi removida do build.
O anfitriÃ£o volta a compartilhar com `getDisplayMedia` do WebView2: o botÃ£o **Transmitir**
abre o seletor do Windows e a faixa de vÃ­deo entra na **mesma conexÃ£o WebRTC** da cÃ¢mera,
sem peer separado e sem rota `/api/screen/*`. Nada de captura ou codificaÃ§Ã£o Ã© feito em
Rust; o WebRTC do WebView negocia resoluÃ§Ã£o e taxa de bits.

Enquanto a tela estÃ¡ no ar a janela do Grape Ã© marcada com `WDA_EXCLUDEFROMCAPTURE`
(`SetWindowDisplayAffinity`): ela continua visÃ­vel no monitor, mas desaparece de toda
captura, entÃ£o nÃ£o se espelha dentro da prÃ³pria transmissÃ£o. O pedido chega por
`POST /api/window/capture.php`, que sÃ³ aceita chamadas de `127.0.0.1` â€” o IPC do Tauri
exigiria uma permissÃ£o de app que o pacote nÃ£o carrega de forma confiÃ¡vel.

#### 8.1 O que foi verificado nesta rodada

| VerificaÃ§Ã£o | Resultado |
|---|---|
| Build sem `windows-capture`, Media Foundation ou DXGI | **Aprovado** â€” binÃ¡rio de release compila e a suÃ­te passa |
| Janela oculta da captura | **Aprovado** â€” com a transmissÃ£o no ar `GetWindowDisplayAffinity` retorna `0x11` (`WDA_EXCLUDEFROMCAPTURE`); parar volta a `0x0` |
| Captura real pelo seletor | **Aprovado** â€” o seletor do WebView2 ("Escolha o que compartilhar com localhost:8443") abriu e, em **Tela Inteira â†’ Compartilhar**, entregou uma faixa 1366x768 |
| Convidado recebendo a tela | **Aprovado** â€” um convidado em navegador na mesma mÃ¡quina recebeu vÃ­deo `1366x768` ao vivo pelo WebRTC e viu a Ã¡rea de trabalho com a janela do Grape ausente |
| Parar pelo modal do Grape | **Aprovado** â€” `#stop-stream-modal` â†’ "Parar transmissÃ£o"; a afinidade volta a `0x0` e o convidado perde a faixa |
| Encerrar pelo botÃ£o do navegador/barra do Windows | **Parcial** â€” a barra do WebView2 ("â€¦ estÃ¡ compartilhando sua tela") aparece; o `track.onended` que a trata estÃ¡ ligado, mas nÃ£o foi exercitado nesta rodada |
| Transmitir sem ser anfitriÃ£o | **Aprovado** â€” o botÃ£o fica `aria-disabled` e o clique avisa "Apenas o anfitriÃ£o transmite a tela desta sala" |
| Layout a 1366x768 | **Aprovado** â€” dock e palco sem quebra nesta resoluÃ§Ã£o |
| Segundo computador pela Radmin VPN | **NÃ£o testÃ¡vel** â€” depende de duas mÃ¡quinas |

#### 8.2 Detalhes verificados

- **Sem seletor prÃ³prio.** O modal `#screen-picker-modal` e todo o CSS `.picker-*` foram
  removidos; o Ãºnico modal restante Ã© o de encerrar a transmissÃ£o.
- **Entrada na conexÃ£o existente.** `addOrReplaceTrack('screen', track)` troca a faixa nos
  senders jÃ¡ criados ou renegocia um transceiver `recvonly`; nenhuma conexÃ£o paralela Ã©
  aberta.
- **Estado sincronizado.** `syncPeerSenders` anuncia `media-state` ao mexer nas faixas, entÃ£o
  HOST/transmitindo fica correto em todos os caminhos, nÃ£o sÃ³ no botÃ£o de transmitir.
- **Limpeza ao sair.** Sair da sala ou encerrar a transmissÃ£o para as faixas de captura e
  devolve a afinidade da janela (`WDA_NONE`), inclusive quando o app fica sem rede.
- **SÃ³ o anfitriÃ£o.** A sala mostra uma tela por vez; a checagem de `isHost` jÃ¡ existia no
  metadado e agora tambÃ©m barra a captura, para ninguÃ©m abrir o seletor Ã  toa.
- **PreferÃªncias antigas.** O bloco `screen` do `config.json` continua aceito e sÃ³ Ã©
  normalizado; nenhum campo dirige mais a transmissÃ£o. O painel "TransmissÃ£o de tela" da
  tela de ConfiguraÃ§Ãµes e os endpoints `/api/screen/info.php` e `/api/screen/settings.php`
  foram removidos.
### 9. Chat â€” aprovado localmente

- Dois WebSockets, anfitriÃ£o e convidado, trocaram mensagens de chat.
- O servidor entregou a mensagem ao outro participante e o teste confirmou o texto.
- Limite de 500 caracteres e validaÃ§Ã£o de payload sÃ£o aplicados no servidor.
- A mensagem Ã© enviada como texto e escapada uma Ãºnica vez no cliente.

### 10. Expulsar/silenciar â€” parcial

- `admin-kick` foi testado: o convidado recebeu `kicked`, o socket fechou e o servidor
  transmitiu a saÃ­da apÃ³s a desconexÃ£o.
- `admin-mute` nÃ£o foi validado por um teste automatizado especÃ­fico nem por Ã¡udio real.
  A existÃªncia do caminho de mensagem nÃ£o prova o comportamento de mute no WebRTC.

### 11. Bloquear sala / limite â€” aprovado localmente

- Com o limite configurado, a entrada de um participante excedente foi recusada.
- `admin-lock` bloqueou novas entradas; o teste confirmou o evento `room-lock`.
- O anfitriÃ£o e participantes jÃ¡ presentes continuaram na sala.

### 12. Renomear/transferir/reconectar â€” parcial

- `admin-rename` foi testado e o evento `room-renamed` chegou aos clientes.
- A transferÃªncia de anfitriÃ£o e a reconexÃ£o apÃ³s queda de rede nÃ£o foram testadas.
- A sala Ã© removida quando o anfitriÃ£o sai e nÃ£o hÃ¡ participantes; esse caminho foi
  exercitado no teste de reset/limpeza.

## Testes automatizados executados

Comando usado neste ambiente (sem Visual Studio, com LLVM + cargo-xwin):

```powershell
$env:PATH='C:\Users\kaua\grape-tools\bin;C:\Users\kaua\grape-tools\cargo-xwin;C:\Users\kaua\grape-tools\llvm\LLVM\bin;' + $env:Path
cargo xwin test --target x86_64-pc-windows-msvc --xwin-arch x86_64 --test e2e --no-run --message-format short
# executar o binÃ¡rio de teste mais recente:
& (Get-ChildItem target\x86_64-pc-windows-msvc\debug\deps\e2e-*.exe |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName --nocapture
```

Resultado: **1 passed; 0 failed** em aproximadamente 6,4 s.

Testes prÃ³prios do compartilhamento nativo (18 casos em `tests/screen.rs`, executados
individualmente porque `cargo test` nÃ£o roda atravÃ©s do `cargo xwin`):

```powershell
cargo xwin test --release --target x86_64-pc-windows-msvc --xwin-arch x86_64 --no-run
& (Get-ChildItem target\x86_64-pc-windows-msvc\release\deps\screen-*.exe |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName --test-threads=1
```

```
test result: ok. 18 passed; 0 failed; 0 ignored
```

Cobertura: detecÃ§Ã£o de codecs e codificadores (nada Ã© marcado como disponÃ­vel sem passar na
sonda), estados distinguÃ­veis (disponÃ­vel/indisponÃ­vel/falha na inicializaÃ§Ã£o/nÃ£o
suportado), seleÃ§Ã£o automÃ¡tica com fallback para software, escolha manual validada contra o
hardware, encoder escolhido Ã© o que realmente Ã© ativado, sanitizaÃ§Ã£o e persistÃªncia das
preferÃªncias, perfis de resoluÃ§Ã£o, redimensionamento/corte de quadros de tamanho Ã­mpar,
enumeraÃ§Ã£o e resoluÃ§Ã£o de fontes, ciclo de vida da sessÃ£o de captura (inclusive liberar o
item ao derrubar a sessÃ£o) e o formato das mensagens de oferta/candidato do peer nativo.

VerificaÃ§Ãµes estÃ¡ticas: `cargo fmt --all --check` e
`cargo xwin clippy --all-targets` sem erros nem avisos.

Testes da sala (JavaScript, sem navegador e sem rede). `tests/js/room-harness.mjs` carrega o
`frontend/assets/js/room.js` real num DOM mÃ­nimo falso e expÃµe suas funÃ§Ãµes internas, entÃ£o
a navegaÃ§Ã£o entre as abas Ã© exercitada de verdade, com `getDisplayMedia` e WebRTC trocados
por stubs:

```powershell
node tests/js/tab-screen.test.mjs
```

```
PASS  A1 aba ao iniciar minha transmissÃ£o (estava em VÃ­deo) -> "screen"
PASS  A2 preferÃªncia salva tambÃ©m vira tela -> "screen"
PASS  A3 transmissÃ£o ativa -> true
PASS  B1 aba ao iniciar transmissÃ£o estando em Todos -> "screen"
PASS  B2 grade fechada -> false
PASS  C1 aba apÃ³s eu iniciar transmissÃ£o no Multistream -> "multi"
PASS  D1 aba ao outro comeÃ§ar a transmitir -> "screen"
PASS  E1 aba ao outro parar de transmitir -> "camera"
PASS  F1 aba ao selecionar quem transmite (preferÃªncia VÃ­deo) -> "screen"
PASS  F2 aba ao selecionar quem nÃ£o transmite -> "camera"
PASS  G1 aba ao encerrar minha transmissÃ£o -> "camera"
TODOS OS CASOS PASSARAM
```

Cobertura: iniciar a transmissÃ£o leva sempre para a aba Tela (estando em VÃ­deo ou em Todos),
sem fechar o Multistream de quem jÃ¡ estÃ¡ nele; parar de transmitir volta para VÃ­deo; outra
pessoa comeÃ§ar/parar de transmitir ajusta a aba de quem a estÃ¡ assistindo; e clicar em alguÃ©m
que transmite abre direto na Tela, mesmo com a preferÃªncia salva em VÃ­deo.

O teste inicia o `grape.exe` real com `--server-only --no-ca-install --data-dir <temp>`
em uma porta livre, valida a cadeia TLS com a CA gerada, mantÃ©m cookies de sessÃ£o e
preferÃªncia, exige CSRF e conecta dois WebSockets para chat/SDP.

## O que nÃ£o foi testado

- Duas mÃ¡quinas Windows reais na mesma rede Radmin.
- Firewall de entrada de um segundo PC e descoberta UDP entre PCs.
- Recebimento do vÃ­deo de tela por um convidado em **outra** mÃ¡quina (na mesma mÃ¡quina o
  caminho nativo completo foi validado).
- VÃ¡rios monitores simultÃ¢neos e transmissÃ£o de tela de um monitor secundÃ¡rio.
- Microfone, cÃ¢mera e alto-falante reais.
- ReconexÃ£o apÃ³s suspensÃ£o/queda de rede.
- TransferÃªncia de anfitriÃ£o e mute pela UI.
- InstalaÃ§Ã£o em Windows 11 e em mÃ¡quina sem WebView2.
- Assinatura de cÃ³digo e reputaÃ§Ã£o SmartScreen.

## EvidÃªncias

- `tests/e2e.rs` â€” teste de integraÃ§Ã£o reproduzÃ­vel.
- `MIGRATION_REPORT.md` â€” decisÃµes, arquitetura e limitaÃ§Ãµes.
- `SHA256SUMS.txt` â€” hashes dos artefatos entregues.

## Histórico do compartilhamento de tela

### O Grape é capturado como qualquer janela

Antes: a janela era escondida da captura (`WDA_EXCLUDEFROMCAPTURE`), então quem compartilhava a
tela — inteira ou só o Grape — não o via na transmissão.

Agora: nada esconde a janela. A afinidade é forçada para `WDA_NONE` (0 = aparece na captura) e
confirmada lendo de volta:

- ao criar a janela, ao terminar a animação de entrada e, antes de cada transmissão, por pedido
  da página (`ensureCapturable` → `/api/window/capture.php`, que devolve `{"capturable":true,
  "affinity":0}`);
- uma vigilância a cada 2 s no app corrige a afinidade se algum programa ou sessão anterior
  tiver escondido a janela;
- falhas aparecem no stderr (`[captura] ...`).

Limites que não dependem do app: o seletor do Windows precisa incluir a janela (na tela inteira
ela entra; para só o Grape, escolha "Janela"); o Chromium não entrega ao site a janela que está
desenhando a própria prévia (loop de espelho); e o `SetWindowDisplayAffinity` só aceita ser
mudado de dentro do processo dono da janela.
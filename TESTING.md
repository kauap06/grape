# Testes — Grape 3.0.0

Data dos testes: 06/12/2026.

> **Aviso de honestidade:** os 12 cenários solicitados foram definidos para duas máquinas
> Windows reais conectadas pela Radmin VPN. Neste ambiente havia **apenas uma máquina**
> física disponível. Portanto, nenhum cenário de áudio/vídeo/tela entre dois PCs foi
> executado. Os resultados abaixo distinguem claramente o que foi validado localmente do
> que permanece não testado. Não há afirmação de que os itens marcados como não executados
> funcionem entre máquinas.

## Ambiente

| Item | Valor |
|---|---|
| Sistema | Windows 10 Pro 22H2, build 19045, x64 |
| CPU | Intel Core i5-10210U, 4 núcleos / 8 threads |
| RAM | 19,8 GB |
| Rede | Radmin VPN, adaptador `26.22.182.86/8`; Wi-Fi `192.168.15.6/24` |
| Navegador de teste | Chromium/Edge com a CA local instalada |
| Executável | 10.411.520 bytes, SHA-256 `9B65833CED23959721BBF1BF2675B05CED5565A9FD57A7BB748B895E7C94F997` |
| Instalador | 3.517.843 bytes, SHA-256 `B1371ED27DEE094314B9367E3CDB7280BCCFBAB0F7A037D042E105C11A9B1573` |

Observação: esses hashes correspondem aos artefatos gerados nesta máquina. O hash do
executável pode mudar se o Tauri aplicar metadados de pacote novamente; confira sempre
`SHA256SUMS.txt` na pasta `release/`.

## Resultado resumido

| # | Cenário | Resultado |
|---:|---|---|
| 1 | Instalação NSIS, atalho e desinstalação | **Aprovado localmente** |
| 2 | Primeira execução, CA/HTTPS e persistência da confiança | **Aprovado localmente** |
| 3 | Anfitrião cria sala e recebe código/convite | **Aprovado localmente** |
| 4 | Convidado entra por código | **Aprovado localmente** (duas sessões no mesmo PC) |
| 5 | Convidado entra pelo link Radmin | **Parcial** — URL servida no próprio PC; não testada em outro PC |
| 6 | Áudio bidirecional | **Não executado** |
| 7 | Vídeo bidirecional | **Não executado** |
| 8 | Compartilhamento de tela | **Aprovado localmente, ponta a ponta** — `getDisplayMedia` do WebView2, quadro da tela recebido por um convidado na mesma máquina; entre máquinas não testado |
| 9 | Chat entre anfitrião e convidado | **Aprovado localmente** (WebSocket real) |
| 10 | Silenciar/expulsar participante | **Parcial** — kick automatizado; mute não testado pela UI |
| 11 | Bloquear sala / limite de participantes | **Aprovado localmente** |
| 12 | Renomear, transferir anfitrião e reconectar | **Parcial** — renomear testado; transferência/reconexão não |

## Detalhes dos 12 cenários

### 1. Instalação e desinstalação — aprovado localmente

Executado em 06/12/2026:

```powershell
.\Grape_3.0.0_x64-setup.exe /S /D=C:\Users\kaua\Documents\grape-rust\.finaltest
```

- O instalador retornou 0 e criou `grape.exe` + `uninstall.exe`.
- O executável instalado abriu a janela Tauri e carregou a UI.
- O desinstalador silencioso retornou 0, removeu `grape.exe` e a chave de desinstalação.
- A pasta de dados `%LOCALAPPDATA%\GrapeData` permaneceu, como projetado.
- O caminho padrão para o usuário atual é `%LOCALAPPDATA%\Grape`; os dados ficam em
  pasta separada `%LOCALAPPDATA%\GrapeData` para não serem apagados na desinstalação.

Ressalva: o binário não é assinado. Em outra máquina, SmartScreen pode mostrar um aviso.

### 2. Primeira execução, CA/HTTPS e persistência — aprovado localmente

- A primeira execução gerou a CA `Grape Root CA` e o certificado do servidor.
- A CA foi instalada no repositório `CurrentUser\Root` sem pedir administrador.
- `GET https://127.0.0.1:8443/api/ca-status.php` retornou `installed: true`,
  `stores: ["usuário atual"]` e o thumbprint da CA.
- A página inicial e `room.php` carregaram sem aviso de certificado no WebView2.
- O instalador de CA para convidados (`install-ca.bat`) foi baixado e executado com
  `/silent`; retornou 0 e o certificado apareceu em `certutil -user -store Root`.
- Após fechar e reabrir o Grape, o status continuou `installed: true`; a confiança
  persistiu no repositório do usuário.

### 3. Criar sala — aprovado localmente

Teste automatizado e UI real:

- `POST /api/rooms/create.php` com CSRF e sessão válidos criou a sala.
- A resposta contém `invite_code` com prefixo `G`, `participant_count` e dados da sala.
- A UI redirecionou para `room.php?code=...`.
- O convite foi montado com o IPv4 Radmin selecionado (`26.22.182.86`) e a porta 8443.

### 4. Entrar por código — aprovado localmente

- Duas sessões de navegador no mesmo PC entraram com o mesmo código.
- O servidor recusou entrada sem sessão/CSRF e recusou sala cheia.
- Dois WebSockets reais fizeram `join`; o hub retornou a lista de participantes e os
  eventos de entrada/saída.
- O convidado apareceu na sala e a contagem foi atualizada.

### 5. Link Radmin — parcial

- `https://26.22.182.86:8443/` e `https://26.22.182.86:8443/room.php?code=...` foram
  servidos corretamente a partir do próprio PC.
- A página remota escondeu o painel de rede do anfitrião.
- O painel de certificado remoto mostrou **Certificado do host**, o botão **Baixar** e a
  dica de instalação; **Conferir/Instalar** e os caminhos locais ficaram ocultos.
- `/api/host/networks.php` respondeu 403 quando acessado pelo IP Radmin.
- **Não foi possível** abrir o convite de outro computador; portanto, não se afirma que a
  conexão atravesse a Radmin VPN nem que o firewall de outra máquina permita a entrada.

### 6. Áudio bidirecional — não executado

O Chromium headless usado no ambiente negou `getUserMedia` com
`NotAllowedError: Permission denied`, e não havia uma segunda máquina com microfone.
O código de sinalização de áudio/mute foi exercitado apenas como mensagens WebSocket, não
com captura e reprodução reais.

### 7. Vídeo bidirecional — não executado

Mesmo bloqueio de permissão de câmera do item 6. Nenhuma conclusão sobre vídeo real entre
máquinas pode ser tirada dos testes feitos.

### 8. Compartilhamento de tela — pela web (volta ao caminho do navegador)

A captura nativa (Windows Graphics Capture + Media Foundation) foi removida do build.
O anfitrião volta a compartilhar com `getDisplayMedia` do WebView2: o botão **Transmitir**
abre o seletor do Windows e a faixa de vídeo entra na **mesma conexão WebRTC** da câmera,
sem peer separado e sem rota `/api/screen/*`. Nada de captura ou codificação é feito em
Rust; o WebRTC do WebView negocia resolução e taxa de bits.

Enquanto a tela está no ar a janela do Grape é marcada com `WDA_EXCLUDEFROMCAPTURE`
(`SetWindowDisplayAffinity`): ela continua visível no monitor, mas desaparece de toda
captura, então não se espelha dentro da própria transmissão. O pedido chega por
`POST /api/window/capture.php`, que só aceita chamadas de `127.0.0.1` — o IPC do Tauri
exigiria uma permissão de app que o pacote não carrega de forma confiável.

#### 8.1 O que foi verificado nesta rodada

| Verificação | Resultado |
|---|---|
| Build sem `windows-capture`, Media Foundation ou DXGI | **Aprovado** — binário de release compila e a suíte passa |
| Janela oculta da captura | **Aprovado** — com a transmissão no ar `GetWindowDisplayAffinity` retorna `0x11` (`WDA_EXCLUDEFROMCAPTURE`); parar volta a `0x0` |
| Captura real pelo seletor | **Aprovado** — o seletor do WebView2 ("Escolha o que compartilhar com localhost:8443") abriu e, em **Tela Inteira → Compartilhar**, entregou uma faixa 1366x768 |
| Convidado recebendo a tela | **Aprovado** — um convidado em navegador na mesma máquina recebeu vídeo `1366x768` ao vivo pelo WebRTC e viu a área de trabalho com a janela do Grape ausente |
| Parar pelo modal do Grape | **Aprovado** — `#stop-stream-modal` → "Parar transmissão"; a afinidade volta a `0x0` e o convidado perde a faixa |
| Encerrar pelo botão do navegador/barra do Windows | **Parcial** — a barra do WebView2 ("… está compartilhando sua tela") aparece; o `track.onended` que a trata está ligado, mas não foi exercitado nesta rodada |
| Transmitir sem ser anfitrião | **Aprovado** — o botão fica `aria-disabled` e o clique avisa "Apenas o anfitrião transmite a tela desta sala" |
| Layout a 1366x768 | **Aprovado** — dock e palco sem quebra nesta resolução |
| Segundo computador pela Radmin VPN | **Não testável** — depende de duas máquinas |

#### 8.2 Detalhes verificados

- **Sem seletor próprio.** O modal `#screen-picker-modal` e todo o CSS `.picker-*` foram
  removidos; o único modal restante é o de encerrar a transmissão.
- **Entrada na conexão existente.** `addOrReplaceTrack('screen', track)` troca a faixa nos
  senders já criados ou renegocia um transceiver `recvonly`; nenhuma conexão paralela é
  aberta.
- **Estado sincronizado.** `syncPeerSenders` anuncia `media-state` ao mexer nas faixas, então
  HOST/transmitindo fica correto em todos os caminhos, não só no botão de transmitir.
- **Limpeza ao sair.** Sair da sala ou encerrar a transmissão para as faixas de captura e
  devolve a afinidade da janela (`WDA_NONE`), inclusive quando o app fica sem rede.
- **Só o anfitrião.** A sala mostra uma tela por vez; a checagem de `isHost` já existia no
  metadado e agora também barra a captura, para ninguém abrir o seletor à toa.
- **Preferências antigas.** O bloco `screen` do `config.json` continua aceito e só é
  normalizado; nenhum campo dirige mais a transmissão. O painel "Transmissão de tela" da
  tela de Configurações e os endpoints `/api/screen/info.php` e `/api/screen/settings.php`
  foram removidos.
### 9. Chat — aprovado localmente

- Dois WebSockets, anfitrião e convidado, trocaram mensagens de chat.
- O servidor entregou a mensagem ao outro participante e o teste confirmou o texto.
- Limite de 500 caracteres e validação de payload são aplicados no servidor.
- A mensagem é enviada como texto e escapada uma única vez no cliente.

### 10. Expulsar/silenciar — parcial

- `admin-kick` foi testado: o convidado recebeu `kicked`, o socket fechou e o servidor
  transmitiu a saída após a desconexão.
- `admin-mute` não foi validado por um teste automatizado específico nem por áudio real.
  A existência do caminho de mensagem não prova o comportamento de mute no WebRTC.

### 11. Bloquear sala / limite — aprovado localmente

- Com o limite configurado, a entrada de um participante excedente foi recusada.
- `admin-lock` bloqueou novas entradas; o teste confirmou o evento `room-lock`.
- O anfitrião e participantes já presentes continuaram na sala.

### 12. Renomear/transferir/reconectar — parcial

- `admin-rename` foi testado e o evento `room-renamed` chegou aos clientes.
- A transferência de anfitrião e a reconexão após queda de rede não foram testadas.
- A sala é removida quando o anfitrião sai e não há participantes; esse caminho foi
  exercitado no teste de reset/limpeza.

## Testes automatizados executados

Comando usado neste ambiente (sem Visual Studio, com LLVM + cargo-xwin):

```powershell
$env:PATH='C:\Users\kaua\grape-tools\bin;C:\Users\kaua\grape-tools\cargo-xwin;C:\Users\kaua\grape-tools\llvm\LLVM\bin;' + $env:Path
cargo xwin test --target x86_64-pc-windows-msvc --xwin-arch x86_64 --test e2e --no-run --message-format short
# executar o binário de teste mais recente:
& (Get-ChildItem target\x86_64-pc-windows-msvc\debug\deps\e2e-*.exe |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName --nocapture
```

Resultado: **1 passed; 0 failed** em aproximadamente 6,4 s.

Testes próprios do compartilhamento nativo (18 casos em `tests/screen.rs`, executados
individualmente porque `cargo test` não roda através do `cargo xwin`):

```powershell
cargo xwin test --release --target x86_64-pc-windows-msvc --xwin-arch x86_64 --no-run
& (Get-ChildItem target\x86_64-pc-windows-msvc\release\deps\screen-*.exe |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName --test-threads=1
```

```
test result: ok. 18 passed; 0 failed; 0 ignored
```

Cobertura: detecção de codecs e codificadores (nada é marcado como disponível sem passar na
sonda), estados distinguíveis (disponível/indisponível/falha na inicialização/não
suportado), seleção automática com fallback para software, escolha manual validada contra o
hardware, encoder escolhido é o que realmente é ativado, sanitização e persistência das
preferências, perfis de resolução, redimensionamento/corte de quadros de tamanho ímpar,
enumeração e resolução de fontes, ciclo de vida da sessão de captura (inclusive liberar o
item ao derrubar a sessão) e o formato das mensagens de oferta/candidato do peer nativo.

Verificações estáticas: `cargo fmt --all --check` e
`cargo xwin clippy --all-targets` sem erros nem avisos.

O teste inicia o `grape.exe` real com `--server-only --no-ca-install --data-dir <temp>`
em uma porta livre, valida a cadeia TLS com a CA gerada, mantém cookies de sessão e
preferência, exige CSRF e conecta dois WebSockets para chat/SDP.

## O que não foi testado

- Duas máquinas Windows reais na mesma rede Radmin.
- Firewall de entrada de um segundo PC e descoberta UDP entre PCs.
- Recebimento do vídeo de tela por um convidado em **outra** máquina (na mesma máquina o
  caminho nativo completo foi validado).
- Vários monitores simultâneos e transmissão de tela de um monitor secundário.
- Microfone, câmera e alto-falante reais.
- Reconexão após suspensão/queda de rede.
- Transferência de anfitrião e mute pela UI.
- Instalação em Windows 11 e em máquina sem WebView2.
- Assinatura de código e reputação SmartScreen.

## Evidências

- `tests/e2e.rs` — teste de integração reproduzível.
- `MIGRATION_REPORT.md` — decisões, arquitetura e limitações.
- `SHA256SUMS.txt` — hashes dos artefatos entregues.
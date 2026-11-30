# Grape

O [Grape](https://grapeapp06.github.io/grape/) é um aplicativo para chamadas de voz e vídeo em grupos pequenos. Também permite compartilhar a tela, conversar por mensagens e administrar participantes em salas privadas.

O computador de quem cria a sala hospeda os serviços do aplicativo. As outras pessoas entram pelo navegador ou pelo próprio Grape, usando um código de convite. A conexão pode ser feita pela Radmin VPN, pela rede local ou pela Internet quando a rede do host permite acesso externo.

**[Baixar Grape para Windows](https://github.com/kauap06/grape/releases/latest)** | **[Acessar o site oficial](https://grapeapp06.github.io/grape/)**

## Principais recursos

### Chamadas de voz e vídeo

Os participantes podem ativar ou silenciar o próprio microfone e ligar ou desligar a câmera. O aplicativo permite escolher microfones, câmeras e alto falantes nas configurações. Durante a chamada, é possível trocar a câmera ou o microfone sem sair da sala nem interromper a chamada.

### Transmissão de tela

Compartilhe a tela inteira, uma janela de aplicativo ou uma aba do navegador. O seletor do navegador permite escolher a fonte da transmissão, que fica disponível para as pessoas na sala.

### Visualização de várias transmissões

Até quatro transmissões podem ser exibidas ao mesmo tempo em uma galeria com proporção 16:9. A organização se adapta à quantidade de telas abertas. Um duplo clique coloca uma transmissão em foco; Esc ou um clique fora retorna à galeria. Fechar um bloco apenas o retira da visualização, sem encerrar a transmissão de quem compartilha.

### Chat em tempo real

Envie mensagens para todos os participantes. As mensagens mostram o nome de quem enviou e o horário. Quando uma mensagem chega com o chat fechado, a interface indica que há conteúdo novo.

### Participantes e moderação

A lista de participantes mostra quem está na sala e quem está falando. O host pode silenciar participantes, desligar a câmera de outra pessoa e removê-la da sala. Também existe a opção de silenciar todos.

### Perfil e preferências

Defina o nome exibido e uma foto de perfil. É possível personalizar os sons de entrada, saída, silenciamento, reativação e início de transmissão. As configurações de áudio, dispositivos e aparência ficam salvas no navegador.

O modo compacto reduz transparências e deixa a interface mais simples. O Grape também respeita a configuração de redução de movimento do Windows.

## Como instalar e iniciar

O próprio `Grape.exe` funciona como instalador automático e inicializador. Não é necessário baixar um instalador separado.

1. Abra a página de [versões do Grape](https://github.com/kauap06/grape/releases/latest) e baixe `Grape.exe`.
2. Salve o arquivo em uma pasta do computador e dê dois cliques para iniciar.
3. Na primeira execução, o instalador integrado extrai os arquivos para `%LOCALAPPDATA%\Grape\app`, prepara os componentes incluídos e inicia os serviços. Essa etapa pode levar alguns minutos e requer cerca de 1,2 GB de espaço livre.
4. Quando o Grape perguntar se você confia no certificado local, escolha **Instalar certificado**. A instalação é feita na conta atual do Windows e não exige abrir um terminal nem instalar PHP, MariaDB, Caddy ou WebView2 separadamente.
5. Aguarde a confirmação de que os serviços estão prontos. A janela do Grape será aberta automaticamente.
6. Crie uma sala e envie o código de convite aos participantes.

Se o Firewall do Windows solicitar acesso à rede, permita o acesso em redes privadas para que outras pessoas consigam alcançar o host. Fechar a janela do Grape encerra os serviços e a sala.

## Como convidar outras pessoas

O Grape usa um código de 12 caracteres para identificar a sala e o endereço do computador que a hospeda. O botão ao lado do nome da sala copia somente esse código.

Os convidados não precisam instalar o Grape. Eles podem entrar pelo Chrome, Edge ou Brave. Quem já tiver o aplicativo também pode informar o código no campo **Entrar**.

Antes de abrir a sala pela primeira vez, cada convidado precisa confiar no certificado do host. O Grape gera um arquivo chamado `install-ca.bat` para essa finalidade.

No computador que hospeda a sala:

1. Abra o Explorador de Arquivos.
2. Cole este caminho na barra de endereço: `%LOCALAPPDATA%\Grape\app\deploy\ca\dist`.
3. Envie o arquivo `install-ca.bat` aos convidados junto com o código da sala.

No computador de cada convidado:

1. Dê dois cliques em `install-ca.bat` e confirme a instalação do certificado.
2. Se o SmartScreen aparecer, selecione **Mais informações** e depois **Executar assim mesmo**.
3. Feche todas as janelas do navegador e abra-o novamente.
4. Digite o código de 12 caracteres no campo **Entrar** do Grape ou abra a sala pelo navegador.

O arquivo contém somente o certificado público do host. Ele não contém senha. Se o host gerar outro certificado, será necessário enviar e instalar o novo arquivo. No Firefox, a importação do certificado é manual. Consulte [docs/CERTIFICADOS.md](docs/CERTIFICADOS.md).

## Como a conexão funciona

O Grape não depende de um serviço central para criar ou manter as salas. O computador do host executa localmente os serviços necessários, e os participantes se conectam a ele. A janela do aplicativo usa um navegador integrado, então o host não precisa abrir outro navegador.

Para conectar convidados, todos precisam conseguir alcançar o computador host. As opções mais simples são:

- **Radmin VPN:** o host e os convidados precisam estar conectados à mesma rede virtual.
- **Rede local:** todos precisam estar na mesma rede.
- **Internet:** exige um endereço público alcançável, encaminhamento da porta 8443 no roteador e liberação da porta no firewall. Conexões sob CGNAT ou com bloqueios de rede podem não funcionar.

A conexão precisa usar HTTPS para liberar câmera, microfone e transmissão de tela no navegador.

## Requisitos

**Computador host**

- Windows 10 ou Windows 11, 64 bits.
- Cerca de 1,2 GB de espaço livre para a primeira execução.
- Radmin VPN conectado ou acesso por uma rede local. Para acesso pela Internet, é necessário configurar a rede e o roteador.

**Convidados**

- Chrome, Edge ou Brave atualizados. O Firefox também funciona, mas exige importar o certificado manualmente.
- Acesso de rede ao computador que hospeda a sala.
- Certificado do host instalado antes de entrar pela primeira vez.

## Limitações

- Cada sala aceita até 10 pessoas.
- O áudio, o vídeo e as transmissões usam conexões diretas entre os navegadores. O consumo de rede e processamento aumenta conforme mais participantes e telas entram na chamada.
- O Grape não inclui um servidor TURN ou serviço de retransmissão de mídia. Algumas redes restritivas, firewalls e conexões sob CGNAT podem impedir a conexão direta.
- As chamadas não são gravadas.
- O chat não mantém histórico. As mensagens ficam disponíveis enquanto a sala está aberta.
- A sala funciona enquanto o Grape permanece aberto no computador host.
- Não há login ou conta. O perfil e as preferências ficam armazenados localmente no navegador.

## Problemas comuns

| Problema | O que verificar |
|---|---|
| O Grape não inicia | Confirme se há espaço livre, se o arquivo foi extraído de um ZIP e se o Windows ou o antivírus não bloqueou o executável. Se o SmartScreen aparecer, confira a origem do arquivo e use **Mais informações** para continuar. |
| O código não abre a sala | Confirme se o host está com o Grape aberto, se o código tem 12 caracteres e se os convidados conseguem acessar o host pela mesma rede Radmin ou local. |
| O navegador informa que a conexão não é segura | Execute o `install-ca.bat` enviado pelo host, feche todas as janelas do navegador e abra novamente. No Firefox, importe o certificado manualmente. |
| A câmera ou o microfone não funcionam | Verifique as permissões do navegador e do Windows. Feche outros aplicativos que possam estar usando o dispositivo e selecione o dispositivo correto nas configurações do Grape. |
| A transmissão não começa | Escolha uma tela, janela ou aba no seletor do navegador. Verifique se o navegador está atualizado e se outro aplicativo não está bloqueando a captura. |

## Desenvolvimento

O aplicativo de sala é escrito em PHP e utiliza serviços locais incluídos no pacote. A janela para Windows é feita em C# com WebView2 e inicia os serviços automaticamente. O código fonte e as instruções de compilação estão disponíveis no repositório.

Consulte [README-BUILD.md](README-BUILD.md) para compilar e empacotar o aplicativo.

## Licença

O Grape é distribuído sob a licença MIT.

# Grape

O Grape é um aplicativo para conversar por voz e vídeo, compartilhar a tela e trocar mensagens com um grupo pequeno. Ele funciona em salas privadas: uma pessoa hospeda a sala no próprio computador e as outras entram pelo navegador, usando a mesma rede Radmin VPN ou a mesma rede local.

O aplicativo é distribuído pelo instalador `GrapeSetup-<versão>.exe`. Ele já inclui o servidor, o banco de dados e o atualizador que o Grape usa. Não é preciso instalar um servidor à parte nem criar uma conta. Também é possível gerar um executável único a partir do código, mas o instalador é o formato recomendado porque permite atualizações automáticas.

## O que o Grape oferece

### Voz e vídeo

Cada participante pode ligar e desligar o próprio microfone e a própria câmera. Durante a chamada, o Grape destaca quem está falando e permite escolher os dispositivos de áudio e vídeo nas configurações.

### Compartilhamento de tela

Qualquer participante pode compartilhar a tela inteira, uma janela de aplicativo ou uma aba do navegador. O navegador pede para escolher a fonte, e a transmissão aparece para todos na sala. Quem compartilha pode encerrar pelo botão do Grape ou pelo aviso do próprio navegador.

### Várias telas

Até quatro compartilhamentos de tela podem aparecer ao mesmo tempo. A visão de várias telas organiza as transmissões em uma galeria 16:9, com posições diferentes para uma, duas, três ou quatro telas. Um duplo clique abre uma transmissão em foco; a tecla Esc ou um clique fora volta à galeria. Clicar na identificação de um participante abre a aba individual da tela dele. Fechar um bloco só o remove da galeria: o compartilhamento continua.

### Câmera flutuante

Quando você está assistindo à tela de outra pessoa, sua câmera, se estiver ligada, pode aparecer em uma janela flutuante sobre a transmissão. Arraste a janela para posicioná-la, redimensione pelos cantos mantendo a proporção 16:9 e feche quando quiser. O Grape lembra o tamanho escolhido.

### Moderação da sala

Quem criou a sala pode silenciar ou reativar o microfone de um participante, desligar a câmera à força e remover a pessoa da sala. Também há uma ação para silenciar todos. As ações de moderação ficam disponíveis para o host no menu de cada participante; silenciar todos também aparece na lista de pessoas.

### Chat

O chat envia mensagens em tempo real para todos os participantes, com o nome de quem escreveu e o horário. Quando chega uma mensagem com a aba do chat fechada, a aba mostra um indicador `!`.

### Perfil e preferências

Você pode escolher o nome exibido e uma foto de perfil de até 5 MB; a imagem é reduzida antes de ser guardada. Na página **Sons** também é possível trocar os sons de entrada, saída, silenciamento, reativação e início de compartilhamento de tela. Cada som pode ser ouvido, substituído por um arquivo de até 5 MB ou removido para voltar ao padrão. Os sons personalizados ficam no navegador.

O modo compacto deixa a interface com superfícies planas e sem transparências. As preferências de nome, áudio, dispositivos e interface são lembradas neste navegador.

## Como iniciar

1. Baixe `GrapeSetup-<versão>.exe` e dê duplo clique. O instalador não pede administrador e instala em `%LOCALAPPDATA%\Grape\app`.
2. Na primeira execução, o Grape prepara o banco de dados e inicia o servidor. A tela mostra o progresso de cada etapa; isso pode levar alguns minutos e precisa de cerca de 1,2 GB de espaço livre.
3. Se aparecer a pergunta "Confiar no certificado local do Grape?", clique em "Instalar certificado". O Grape instala a autoridade local automaticamente na sua conta do Windows, sem administrador, sem comandos e sem alterar a confiança do sistema inteiro. Se pular essa etapa, o botão "Instalar certificado" fica na barra de título.
4. Aguarde a mensagem de que os serviços estão prontos. O Grape abre sozinho; não é preciso abrir terminal, PHP, MariaDB ou Caddy. Se alguma etapa falhar, a janela informa a etapa, o componente e o log, e permite tentar novamente sem repetir tudo.
5. Para convidar, clique no código ao lado do nome da sala. O botão copia apenas o código. Envie o código e o arquivo `install-ca.bat` para os outros participantes; a próxima seção explica onde encontrá-lo.

### Atualizações automáticas

Ao abrir, o Grape consulta a versão estável mais recente publicada no GitHub sem atrasar a janela. Se houver uma versão nova, ele baixa o instalador em segundo plano e mostra o progresso. Quando o download termina, aparece **Atualização pronta** com as opções **Reiniciar e atualizar** e **Depois**.

Em **Reiniciar e atualizar**, o Grape fecha, o atualizador separado instala a nova versão e o Grape abre de novo sozinho. Se a instalação falhar, o atualizador restaura a versão anterior e reabre o Grape; seus dados, configurações locais, logs e banco de dados são preservados. O download pode ser retomado na próxima abertura e o instalador só é executado depois de conferir a assinatura do manifesto, o SHA-256 e o tamanho do arquivo.

A primeira versão instalada precisa já incluir o `GrapeUpdater.exe`. Instalações muito antigas, feitas apenas com o executável único e sem o atualizador, precisam ser atualizadas uma vez pelo instalador.

O endereço local usado pela janela é `https://localhost:8443`. Você não precisa digitá-lo no computador que hospeda, mas ele também pode ser aberto em um navegador. O código de 12 caracteres já identifica o endereço do host; por isso, o mesmo código funciona no Grape ou no navegador de outra pessoa, sem um servidor central de salas.

O código antigo de 8 caracteres continua válido apenas para salas criadas neste computador. Salas novas usam o código de 12 caracteres para que qualquer participante consiga encontrar o host.

Enquanto a janela estiver aberta, o Grape mantém a sala funcionando. Fechar a janela encerra a sala. Se o Windows Firewall perguntar, permita o acesso em redes privadas; o aviso pode citar Caddy, que é o servidor HTTPS do Grape.

Para encontrar o IP, abra o Radmin VPN no computador que hospeda e veja o endereço IPv4 da máquina.

## Entrando em uma sala

Os convidados não precisam instalar o Grape; o navegador basta. Se já tiverem o Grape, podem digitar o código no campo **Entrar**. Todos precisam conseguir chegar ao endereço do host: pela mesma rede Radmin VPN, pela mesma rede local ou por um endereço público encaminhado no roteador. Antes de abrir a sala, cada convidado precisa confiar no certificado do host. Esse procedimento é feito uma vez para cada certificado.

O Grape gera automaticamente um arquivo `install-ca.bat` para os convidados. No computador que hospeda, ele fica em `%LOCALAPPDATA%\Grape\app\deploy\ca\dist\install-ca.bat`. Para abrir a pasta, cole `%LOCALAPPDATA%\Grape\app\deploy\ca\dist` na barra de endereço do Explorador de Arquivos.

Envie esse arquivo junto com o código da sala. Ele contém apenas o certificado público do host, não uma senha.

No computador do convidado, dê duplo clique em `install-ca.bat` e confirme a instalação. O Windows pode mostrar o aviso do SmartScreen; nesse caso, use "Mais informações" e "Executar assim mesmo". Não é necessário ser administrador.

Depois, feche todas as janelas do navegador e abra de novo. Isso é necessário porque Chrome, Edge e Brave mantêm o erro de certificado em cache enquanto o navegador está aberto.

Digite o código de 12 caracteres no campo **Entrar** do Grape ou abra a sala pelo navegador. O código é o mesmo que aparece ao lado do nome da sala; não é preciso montar nem colar uma URL.

Se o host trocar o certificado, os convidados precisam executar o novo instalador. No Firefox, o certificado é importado manualmente; veja [docs/CERTIFICADOS.md](docs/CERTIFICADOS.md).

A conexão dos convidados precisa ser HTTPS. Um endereço HTTP na rede não libera câmera, microfone ou compartilhamento de tela.

## Requisitos

- Windows 10 ou 11, 64 bits.
- Radmin VPN instalado e conectado no host e nos convidados, ou todos na mesma rede local. Para acesso pela internet, é necessário um endereço público e encaminhamento de porta no roteador.
- Chrome, Edge ou Brave atualizado nos convidados. O Firefox funciona, mas exige a importação manual do certificado.
- Cerca de 1,2 GB de espaço livre no computador que hospeda, para a primeira execução.

O host não precisa de um navegador à parte: a janela do Grape já tem um navegador integrado.

## Problemas comuns

| Situação | O que fazer |
|---|---|
| O Grape não abre | Se o Windows bloquear o arquivo, clique com o botão direito nele, escolha "Propriedades", marque "Desbloquear" e tente de novo. Se o SmartScreen avisar que o aplicativo não é reconhecido, clique em "Mais informações" e "Executar assim mesmo". Confirme que há espaço livre e que o arquivo não está dentro de um ZIP. Se o antivírus bloquear, permita o Grape. |
| Aparece um erro de porta ocupada | O Grape mostra o PID e o nome do programa que está usando a porta. Feche esse programa (por exemplo, outro Grape, Apache/XAMPP, MySQL ou Caddy) e use Tentar novamente. O Grape não encerra processos de outros programas. |
| A inicialização para em uma etapa | A mensagem indica a etapa (por exemplo, banco de dados, certificado ou serviços) e o arquivo de log. Corrija o motivo indicado e clique em Tentar novamente; o Grape repete só a etapa necessária. Se o problema continuar, feche o Grape, execute `bin\stop-host.bat` na pasta `%LOCALAPPDATA%\Grape\app` e abra de novo. |
| Os convidados não conseguem abrir a sala | Confirme que o Grape está aberto no host e que o código tem 12 caracteres. Verifique se o endereço do host aparece no código (rede Radmin/LAN) e se todos estão na mesma rede. Permita o acesso em redes privadas quando o Windows perguntar (o aviso pode citar Caddy). |
| O navegador avisa que a conexão não é segura | Execute o `install-ca.bat` enviado pelo host, feche todas as janelas do navegador e abra de novo. Use um endereço `https://`. No Firefox, importe o certificado manualmente. |
| A câmera ou o microfone não funcionam | Permita o acesso quando o navegador pedir. Verifique as permissões de câmera e microfone no Windows, feche OBS, Zoom, Teams ou outro programa que esteja usando o dispositivo e escolha o dispositivo correto nas configurações do Grape. |
| O compartilhamento de tela não começa | Use o botão de compartilhar tela e escolha uma tela, janela ou aba. Se o seletor não abrir, atualize o navegador e feche outros aplicativos que estejam capturando a tela. |
| O chat funciona, mas a voz ou o vídeo não | A conexão direta entre os navegadores pode estar bloqueada. Confirme se todos estão na mesma VPN e se o firewall permite o Grape. Em redes muito restritivas, pode ser necessário um servidor TURN; os detalhes estão na [referência técnica](docs/REFERENCIA-TECNICA.md). |
| O `install-ca.bat` não executa | Se o SmartScreen bloquear, clique em "Mais informações" e "Executar assim mesmo". Se o arquivo estiver bloqueado, clique com o botão direito nele, escolha "Propriedades" e marque "Desbloquear". Não é preciso executar como administrador. |

## Limitações

A sala aceita até 10 pessoas. Ao criar, o campo começa em 8 e pode ser ajustado até o limite.

A chamada usa uma conexão direta entre os navegadores, sem servidor central de mídia. Cada participante envia áudio, vídeo e tela para os demais. Por isso, quanto mais pessoas e mais telas ao mesmo tempo, maior o consumo de rede e de processamento; a qualidade depende da conexão de cada um.

Não há gravação de chamadas nem histórico de mensagens do chat. As mensagens existem enquanto a sala está aberta.

A sala só funciona enquanto o Grape estiver aberto no host. O Grape não tem servidor de retransmissão (relay) nem TURN: os participantes precisam conseguir uma conexão direta até o host. Radmin VPN e a rede local são os caminhos mais simples. Para acesso pela internet, defina `GRAPE_HOST_IP` com o IP público antes de abrir o Grape, encaminhe a porta 8443 no roteador e permita a porta no firewall; o Caddy inclui esse IP no certificado. Se o endereço não for alcançável (CGNAT, firewall restritivo ou porta não encaminhada), a conexão não funciona. O aplicativo não foi projetado para ser um serviço público de salas.

Não há login nem conta: o perfil e as preferências ficam no navegador. Limpar os dados do navegador pode apagar essas informações.

## Licença

O Grape é distribuído sob a licença MIT.

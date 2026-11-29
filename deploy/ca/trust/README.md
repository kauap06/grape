# Autoridade de certificação compartilhada do Grape

Esta pasta contém os arquivos públicos usados para que todos os hosts do Grape
emitam certificados TLS próprios e os convidados confiem neles sem repetir o
aviso a cada host.

- `grape-root.crt`: certificado público da raiz. É o único que os convidados
  precisam instalar (uma vez por conta do Windows).
- `grape-issuing.pfx`: certificado da CA de emissão **e sua chave privada**.
  É usado pelo launcher de cada host para assinar o certificado daquele PC.
- `grape-issuing.crt`: versão pública da CA de emissão, para conferência.

## Segurança

A chave privada da **raiz** NÃO fica no repositório nem no instalador. Ela foi
mantida fora do projeto em `%USERPROFILE%\.grape-ca\private\grape-root-2026.key`.
Quem tiver a chave da CA de emissão consegue emitir certificados aceitos por
quem confia na raiz; por isso o PFX é um segredo de host. Ele vai apenas no
pacote do host (que precisa assinar o próprio certificado), nunca no
instalador enviado ao convidado, e não deve ser publicado em repositórios
públicos. A senha do PFX está no código do launcher para permitir a emissão
automática. Para produção externa, gere um novo par raiz/emissão e mantenha a
chave da raiz offline.

O certificado de cada host é gerado no primeiro início e renovado a cada
execução (SANs para localhost, nome da máquina, IP do Radmin, IPs de LAN e
loopback), com validade de 397 dias. A CA de emissão vale por 5 anos; a raiz
por 10 anos. Não é necessário reinstalar a raiz quando um host troca de IP.

## Como o modo de compatibilidade funciona

Se estes arquivos não existirem em uma instalação antiga, `bin\start-host.bat`
usa `deploy\Caddyfile.internal` e a CA local do Caddy, como antes. O launcher
também cai nesse modo se não conseguir gerar o certificado do host.

# Verify

[Read in English](README.md)

[![CI](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml)

**Meu PC funcionava ontem. O que mudou?**

App para Linux que cruza as atualizações do sistema com os erros que surgiram depois delas. Ele aponta os principais
suspeitos, sempre com a evidência.

![Os erros, o relatório, o histórico e o tema claro, com dados fictícios](docs/verify.pt-BR.gif)

> Status: etapa 5 de 6, o lançamento para Arch. Hoje ele lista o histórico do pacman, separa os erros novos dos antigos, aponta suspeitos e escreve um
> relatório para compartilhar, no terminal e em uma janela. Veja o [escopo](docs/SCOPE.pt-BR.md).

## Instalar

O Verify está no AUR em dois pacotes: [`verify`](https://aur.archlinux.org/packages/verify), para o terminal, e
[`verify-app`](https://aur.archlinux.org/packages/verify-app), a janela. Isto compila e instala os dois:

```sh
git clone https://aur.archlinux.org/verify.git
cd verify
makepkg -si
```

Para remover: `sudo pacman -Rs verify verify-app`.

Ou compile a partir desta pasta. Precisa do Rust, do SQLite e de uma distribuição com pacman e systemd:

```sh
cargo install --path crates/cli --locked   # o terminal: verify
cargo install --path crates/app --locked   # a janela: verify-app; precisa do GTK 4.12 ou mais novo e do pkgconf
```

Os dois vão para `~/.cargo/bin`. Para remover: `cargo uninstall verify-cli verify-app`.

## Usar

Estes rodam a partir desta pasta, sem instalar. Com ele instalado, use `verify` no lugar de `cargo run --`.

```sh
cargo run -- errors              # erros que surgiram depois da última mudança
cargo run -- errors --since 2026-12-20 --all
cargo run -- report              # um resumo em Markdown para compartilhar
cargo run -- report --copy       # pergunta antes de copiar; precisa do wl-clipboard ou do xclip
cargo run -- history             # as 10 transações mais recentes
cargo run -- history --details   # com cada pacote e as versões
cargo run -- history --all
```

O Verify só lê o sistema. Ele não altera pacotes nem serviços e não acessa a rede. Os textos seguem o idioma do sistema.

## Como um suspeito é escolhido

Regras fixas, sem IA. Um pacote só é suspeito se tiver ligação com o que falhou, e cada erro lista até 3:

| Evidência | Efeito |
|---|---|
| O programa, a unidade ou o kernel em uso que falhou pertence ao pacote | Forte |
| O que falhou depende diretamente do pacote. No empate, vem antes o que menos pacotes usam | Média |
| O que falhou carrega módulos do kernel, e o kernel em uso pertence ao pacote | Média |
| O erro surgiu até 1 hora depois de o computador ou o serviço iniciar pela primeira vez com a mudança | Média |
| O serviço não reiniciou depois da mudança | Diminui a confiança |
| 20 ou mais pacotes mudaram juntos | Diminui a confiança |

Um kernel novo só é suspeito depois que o computador reinicia, mesmo que outros pacotes mudem nesse meio-tempo. Sem ligação, o Verify diz "nenhum suspeito claro". É o que
acontece com programas em Flatpak, contêineres e drivers que ficam fora do pacote do kernel.

Um limite conhecido: o erro de um serviço de um usuário conta como o mesmo de um do sistema se os dois serviços tiverem a
mesma descrição. O suspeito pode então ser o errado, ou um erro novo pode aparecer como antigo.

### Testado quebrando coisas

Em 2026-12-28, um Arch em máquina virtual foi quebrado de propósito, de um jeito por vez, e reiniciado. O Verify
acertou 3 das 7 quebras causadas por um pacote. Nas outras 4 ele não apontou ninguém, e nunca acusou o pacote errado.

| O que foi feito | O que o Verify disse |
|---|---|
| Programa: um `nginx` novo que pede uma biblioteca que não existe | **Acertou:** `nginx`, confiança alta |
| Biblioteca: um `pcre2` novo sem o arquivo de que o `nginx` precisa | **Acertou:** `pcre2`, confiança média |
| O mesmo `pcre2` dentro de uma atualização de 28 pacotes | **Acertou:** só o `pcre2`, confiança baixa |
| Biblioteca de que o próprio pacman precisa (`libnghttp3`) | **Errou:** mostra o erro e avisa que não conseguiu consultar o pacman |
| Módulo do Python removido à força (`python-yaml`) | **Errou:** mostra os erros, "sem suspeito claro" |
| Kernel novo com um módulo danificado, carregado por um serviço do sistema | **Errou:** mostra o erro, "sem suspeito claro" |
| O mesmo módulo, carregado só se o hardware pedir | **Errou:** nada foi escrito no journal, então nenhum erro aparece |
| Erro na configuração do `nginx`, depois de uma atualização do `nano` | **Acertou:** "sem suspeito claro", já que nenhum pacote tem culpa |
| Nada, só reiniciar | **Acertou:** "sem suspeito claro" para os erros do próprio sistema |

Estes resultados são da versão 0.1.0. Desde então, um serviço que não consegue carregar um módulo aponta para o kernel novo.
Isso é testado com as mensagens dessa máquina, mas as quebras não foram repetidas.

São poucos casos, escolhidos por quem escreveu o programa: mostram como ele se comporta e não são uma taxa de acerto.

## Seus dados

O journal apaga registros antigos, então o Verify guarda o próprio histórico de erros e de quando o
computador iniciou, e com qual kernel, por 90 dias, e só você pode lê-lo.
Erros iguais viram um só, e apenas a primeira linha é guardada, sem o seu nome, o nome do computador, pastas pessoais,
e-mails, IPs e outros números. Essa limpeza só reconhece formatos conhecidos: nomes
de redes Wi-Fi, nomes de outras pessoas e uma senha digitada no lugar errado podem ficar. O Verify também guarda o tema que você escolheu para a janela, o ponto
onde parou de ler o journal, o identificador de cada inicialização do computador e, para cada erro, o caminho do programa e a unidade que falhou.
O caminho de um programa na sua pasta pessoal não é guardado, mas o nome e a mensagem dele são. O que passa dos
90 dias é apagado na próxima vez que o Verify abre o histórico. O que foi guardado enquanto o relógio do computador estava adiantado pode ficar mais tempo. O tema fica até você voltar para "Sistema" ou apagar os dados.

O `verify report` esconde os mesmos dados e mostra tudo antes de você copiar. Nomes e versões de
pacotes aparecem nele, sem o seu nome de usuário e sem o nome do computador. A exceção é um computador com o nome da
distribuição, como em `linux-cachyos`. Um gerenciador de área de transferência pode guardar o que você copiar.

```sh
cargo run -- data            # onde fica o histórico e o que ele guarda
cargo run -- data --delete   # apaga tudo
```

## Coletar a cada hora

É opcional e fica desligado até você ligar. Sem isso, o histórico só cresce quando você roda `verify errors` ou
`verify report`, ou abre a interface.

```sh
cargo install --path crates/cli --locked
install -Dm644 -t ~/.config/systemd/user systemd/verify-collect.service systemd/verify-collect.timer
systemctl --user daemon-reload
systemctl --user enable --now verify-collect.timer
```

Para desligar: `systemctl --user disable --now verify-collect.timer`.

## Interface

Tem três páginas: **Erros** (novos e recorrentes, com evidência, suspeitos e o relatório), **Histórico** (pacotes,
reinicializações, kernels e erros em ordem, por período e pacote) e **Dados locais** (o que é guardado e como apagar).
O tema segue o sistema, ou você escolhe claro ou escuro, e o Verify lembra a escolha. Para abrir sem instalar:

```sh
cargo run --release -p verify-app
```

## Desenvolver

```sh
git config core.hooksPath .githooks   # uma vez, depois de clonar
./scripts/verify.sh quick             # regras, traduções, formato, clippy e testes
./scripts/verify.sh full              # também compila em release e confere o log real
./scripts/make_gif.sh                 # refaz as imagens desta página
python3 scripts/rag.py search "journal field unit" --source arch
```

O projeto usa o Claude Code com regras em `CLAUDE.md`, cinco subagents e hooks em `.claude/`. A busca (`rag.py`) é
local e cobre os docs, o código e os manuais instalados do pacman e do systemd.

## Licença

[MIT](LICENSE)

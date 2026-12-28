# Verify

[Read in English](README.md)

[![CI](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml)

**Meu PC funcionava ontem. O que mudou?**

App para Linux que cruza as atualizações do sistema com os erros que surgiram depois delas. Ele aponta os principais
suspeitos, sempre com a evidência.

> Status: etapa 4 de 6. Hoje ele lista o histórico do pacman, separa os erros novos dos antigos, aponta suspeitos e escreve um
> relatório para compartilhar, no terminal e em uma janela. Veja o [escopo](docs/SCOPE.pt-BR.md).

## Usar

Precisa do Rust, do SQLite e de uma distribuição com pacman e systemd.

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
| O erro surgiu até 1 hora depois de o computador ou o serviço iniciar pela primeira vez com a mudança | Média |
| O serviço não reiniciou depois da mudança | Diminui a confiança |
| 20 ou mais pacotes mudaram juntos | Diminui a confiança |

Um kernel novo só é suspeito depois que o computador reinicia, mesmo que outros pacotes mudem nesse meio-tempo. Sem ligação, o Verify diz "nenhum suspeito claro". É o que
acontece com programas em Flatpak, contêineres e drivers que ficam fora do pacote do kernel.

## Seus dados

O journal apaga registros antigos, então o Verify guarda o próprio histórico de erros e de quando o
computador iniciou, e com qual kernel, por 90 dias, e só você pode lê-lo.
Erros iguais viram um só, e apenas a primeira linha é guardada, sem o seu nome, o nome do computador, pastas pessoais,
e-mails, IPs e outros números. Essa limpeza só reconhece formatos conhecidos: nomes
de redes Wi-Fi, nomes de outras pessoas e uma senha digitada no lugar errado podem ficar. O Verify também guarda o ponto
onde parou de ler o journal, o identificador de cada inicialização do computador e, para cada erro, o caminho do programa e a unidade que falhou.
O caminho de um programa na sua pasta pessoal não é guardado, mas o nome e a mensagem dele são. O que passa dos
90 dias é apagado na próxima vez que o Verify abre o histórico.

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
O tema segue o sistema, ou você escolhe claro ou escuro. Precisa do GTK 4.12 ou mais novo, e do `pkgconf` para compilar:

```sh
cargo run --release -p verify-app
```

## Desenvolver

```sh
git config core.hooksPath .githooks   # uma vez, depois de clonar
./scripts/verify.sh quick             # regras, traduções, formato, clippy e testes
./scripts/verify.sh full              # também compila em release e confere o log real
python3 scripts/rag.py search "journal field unit" --source arch
```

O projeto usa o Claude Code com regras em `CLAUDE.md`, cinco subagents e hooks em `.claude/`. A busca (`rag.py`) é
local e cobre os docs, o código e os manuais instalados do pacman e do systemd.

## Licença

[MIT](LICENSE)

# Verify

[Read in English](README.md)

[![CI](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml)

**Meu PC funcionava ontem. O que mudou?**

App para Linux que cruza as atualizações do sistema com os erros que surgiram depois delas. A próxima etapa vai apontar
os principais suspeitos, sempre com a evidência.

> Status: etapa 2 de 5. Hoje ele lista o histórico do pacman e separa os erros novos dos antigos. Veja o [escopo](docs/SCOPE.pt-BR.md).

## Usar

Precisa do Rust, do SQLite e de uma distribuição com pacman e systemd.

```sh
cargo run -- errors              # erros que surgiram depois da última mudança
cargo run -- errors --since 2026-12-20 --all
cargo run -- history             # as 10 transações mais recentes
cargo run -- history --details   # com cada pacote e as versões
cargo run -- history --all
```

O Verify só lê o sistema. Ele não altera pacotes nem serviços e não acessa a rede. Os textos seguem o idioma do sistema.

## Seus dados

O journal apaga registros antigos, então o Verify guarda o próprio histórico de erros por 90 dias, e só você pode lê-lo.
Erros iguais viram um só, e apenas a primeira linha é guardada, sem o seu nome, o nome do computador, pastas pessoais,
e-mails, IPs e outros números. Essa limpeza só reconhece formatos conhecidos: nomes
de redes Wi-Fi, nomes de outras pessoas e uma senha digitada no lugar errado podem ficar. O Verify também guarda o ponto
onde parou de ler o journal.

```sh
cargo run -- data            # onde fica o histórico e o que ele guarda
cargo run -- data --delete   # apaga tudo
```

## Coletar a cada hora

É opcional e fica desligado até você ligar. Sem isso, o histórico só cresce quando você roda `verify errors`.

```sh
cargo install --path crates/cli --locked
install -Dm644 -t ~/.config/systemd/user systemd/verify-collect.service systemd/verify-collect.timer
systemctl --user daemon-reload
systemctl --user enable --now verify-collect.timer
```

Para desligar: `systemctl --user disable --now verify-collect.timer`.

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

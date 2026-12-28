# Verify

[Read in English](README.md)

[![CI](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/antonioBaesso/Verify/actions/workflows/ci.yml)

**Meu PC funcionava ontem. O que mudou?**

App para Linux que vai cruzar as atualizações do sistema com os erros que surgiram depois delas e mostrar os
principais suspeitos, sempre com a evidência.

> Status: etapa 1 de 5. Hoje ele lista o histórico do pacman. Veja o [escopo](docs/SCOPE.pt-BR.md).

## Usar

Precisa do Rust e de uma distribuição com pacman.

```sh
cargo run -- history             # as 10 transações mais recentes
cargo run -- history --details   # com cada pacote e as versões
cargo run -- history --all
```

O Verify só lê o log. Ele não altera o sistema nem acessa a rede. Os textos seguem o idioma do sistema.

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

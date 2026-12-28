# Verify

**Meu PC funcionava ontem. O que mudou?**

App para Linux que vai cruzar as atualizações do sistema com os erros que surgiram depois delas e mostrar os
principais suspeitos, sempre com a evidência.

> Status: etapa 1 de 5. Hoje ele lista o histórico do pacman. Veja o [escopo](docs/ESCOPO.md).

## Usar

Precisa do Rust e de uma distribuição com pacman.

```sh
cargo run -- historico              # as 10 transações mais recentes
cargo run -- historico --detalhes   # com cada pacote e as versões
cargo run -- historico --todas
```

O Verify só lê o log. Ele não altera o sistema nem acessa a rede.

## Testar

```sh
cargo test
cargo clippy --all-targets -- -D warnings
```

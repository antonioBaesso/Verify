# Arquitetura

[Read in English](ARCHITECTURE.md)

O motivo de cada escolha está em [SCOPE.pt-BR.md](SCOPE.pt-BR.md). Aqui ficam as regras. As marcadas com ⚙ são conferidas por
`scripts/check_arch.py`.

| Camada | Faz | Pode depender de |
|---|---|---|
| `core` | Regras puras: interpretar, agrupar, comparar, escolher suspeitos | nenhuma |
| `collector` | Lê pacman, journal e systemd; grava o SQLite e o tema escolhido | `core` |
| `words` | Textos para pessoas nos dois idiomas, e o relatório | `core`, `collector` |
| `cli` | Argumentos e texto no terminal | `core`, `collector`, `words` |
| `app` | Janela em GTK 4 | `core`, `collector`, `words` |

1. ⚙ As dependências seguem a tabela.
2. ⚙ `core` não acessa arquivo, processo, ambiente, rede ou relógio, e não escreve na tela. Recebe texto e hora prontos.
3. ⚙ Sem rede, sem `unsafe`, sem shell e sem elevar privilégios.
4. ⚙ Arquivos de `src` têm até 400 linhas.
5. Regra de negócio fica no `core`. `cli` e `app` só traduzem entrada e saída.
6. Formato do journal ou do SQLite não aparece nos tipos do `core`.
7. Entrada malformada é contada e relatada. Não causa `panic` nem some em silêncio.
8. Sem abstração antes do segundo uso real.
9. O `core` e o `collector` não têm textos para pessoas: devolvem valores, e quem mostra escolhe o idioma.

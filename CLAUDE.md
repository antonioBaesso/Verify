# Verify: regras do projeto

App para Arch Linux e derivadas que cruza atualizações do pacman com erros novos do journal. Núcleo em Rust, interface
futura em Flutter. `docs/ESCOPO.md` manda; as regras estão em `docs/ARQUITETURA.md` e `docs/SEGURANCA.md`.

## Como trabalhar
1. Faça só a etapa pedida. O que o escopo deixa para depois não entra.
2. Busque contexto antes de supor: `python3 scripts/rag.py buscar "termos"`. Para pacman e systemd use `--fonte arch`,
   com termos em inglês: são os manuais instalados nesta máquina.
3. Comece pelo teste que prova o critério de aceite.
4. Rode `./scripts/verify.sh quick`. Antes de fechar uma etapa, `full`.
5. Peça as revisões que a mudança exige, em paralelo, e corrija o que for confirmado:

| Subagent | Quando |
|---|---|
| `testador` | Toda mudança de comportamento |
| `arquiteto` | Arquivo novo, camada nova ou código movido |
| `seguranca` | Entrada externa, processo, SQL, permissão, dependência ou unidade do systemd |
| `protecao-dados` | Coletar, guardar, mostrar ou exportar dados; `fixtures/` |
| `commitador` | Por último, quando a pessoa pedir o commit |

Mudança só de texto não precisa de revisão.

## Limites
- O sistema é somente leitura. Não instale pacotes, não ligue serviços e não use `sudo`: peça à pessoa.
- Não leia o journal real sem necessidade. Não copie dados reais para `fixtures/` sem limpar.
- Não contorne um hook. Se ele estiver errado, diga qual regra e por quê.
- Não enfraqueça um teste para ele passar.
- Código em inglês; textos, testes, docs e commits em português.

# Verify: escopo

[Read in English](SCOPE.md)

Escrito em 2026-12-28. Este documento manda: o que não está na versão 1 fica para depois.

## Problema

Em distribuições rolling release, uma atualização troca dezenas de pacotes de uma vez. Quando algo para de
funcionar, a resposta está espalhada entre o log do pacman, o journal e o systemd, e a pessoa cruza tudo à mão.

**Para quem:** quem usa Arch, CachyOS e derivadas no desktop e sabe abrir um terminal, mas não quer investigar
logs a cada quebra.

**Promessa:** em menos de um minuto, ver o que mudou, quais erros são novos e quais pacotes são suspeitos.

## Princípios

1. **Suspeito não é culpado.** O app mostra evidência e nunca afirma que encontrou a causa.
2. **Só fatos.** Sem dados suficientes, ele diz "não sei" e explica o que falta.
3. **Somente leitura.** A versão 1 não altera pacotes, serviços nem snapshots e não pede senha de administrador.
4. **Tudo local.** Logs contêm dados pessoais. A versão 1 não acessa a rede.
5. **Dois idiomas.** O app segue o idioma do sistema: português ou inglês.

## Versão 1

### Funcionalidades e critérios de aceite

**F1. Histórico de mudanças**
- Lê `/var/log/pacman.log` e agrupa por transação: instalados, atualizados, removidos e revertidos.
- Mostra versão antiga e nova. Uma transação interrompida aparece como incompleta.
- Uma linha desconhecida é ignorada e contada, sem derrubar a leitura.

**F2. Erros novos**
- Por padrão, compara com a última transação que mexeu em pacotes, mesmo interrompida.
- Lê o journal em JSON (prioridade `err` ou mais grave) e as unidades com falha, do sistema e do usuário.
- Agrupa mensagens iguais, ignorando PIDs, endereços e números variáveis.
- Um erro só é "novo" se não aparecia no histórico anterior à mudança. Se esse histórico for curto, a tela avisa.

**F3. Linha do tempo**
- Mostra transações, reinicializações, trocas de kernel e erros novos em ordem.
- Filtra por período e por pacote.

**F4. Suspeitos**
- Para cada erro novo, lista até 3 pacotes, com os motivos por extenso.
- Sem ligação plausível, mostra "nenhum suspeito claro".

**F5. Relatório**
- Copia um resumo em Markdown para usar em fóruns e issues.
- Oculta nome de usuário, nome da máquina e IPs, e mostra a prévia antes de copiar.

### Como um suspeito é escolhido

Regras fixas e explicáveis, sem IA:

| Sinal | Peso |
|---|---|
| O executável ou a unidade que falhou pertence ao pacote alterado | Forte |
| O pacote alterado é dependência direta de quem falhou | Médio |
| O erro surgiu pouco depois de a mudança entrar em vigor | Médio |
| Muitos pacotes mudaram na mesma transação | Reduz a confiança |

**Entrar em vigor não é o mesmo que instalar.** Um kernel novo só vale após reiniciar, e um serviço já aberto pode
continuar com a biblioteca antiga. A contagem começa no boot ou no reinício do serviço, não na hora do pacman.

### Fora da versão 1

- Reverter pacotes ou restaurar snapshots
- IA, contas, nuvem ou telemetria
- apt, dnf e outros gerenciadores
- Monitor de CPU/RAM, notificações e widget do Plasma

## O que foi conferido na máquina de desenvolvimento

| Fato | Consequência |
|---|---|
| `pacman.log` é legível sem root e vai de 2026-07-16 a 2026-12-27, com 153 transações e 3.710 atualizações | F1 é viável e já há dados reais para testar |
| O usuário lê o journal, por estar nos grupos `wheel` e `sys` | F2 funciona sem senha aqui. Em outra máquina, o app precisa detectar a falta de acesso |
| **O journal só guarda 2 boots, desde 2026-12-26** | Maior risco: não dá para comparar com semanas atrás. O Verify precisa manter o próprio histórico |
| Há 35 linhas de erro no boot atual | Sem agrupar e comparar, a lista vira ruído |
| Há uma falha real: o autostart do Vesktop | Bom primeiro caso de teste |
| O sistema usa btrfs, snapper e dois kernels | Reverter é viável numa versão futura |
| Rust e CMake não estão instalados | São necessários para o núcleo e para compilar Flutter no Linux |

## Arquitetura

```mermaid
flowchart LR
    L["pacman.log"] --> C
    J["journal"] --> C
    S["systemd"] --> C
    C["Coletor (Rust)<br>timer do usuário"] --> DB[("SQLite<br>histórico local")]
    DB --> N["Núcleo (Rust)<br>regras puras"]
    N --> CLI["CLI"]
    N --> B["Serviço D-Bus<br>da sessão"]
    B --> UI["Interface (Flutter)"]
```

| Decisão | Por quê |
|---|---|
| Rust no núcleo | Binário leve, bom para ler logs grandes, e uma habilidade nova no portfólio |
| Flutter na interface | Reaproveita a experiência do Kairos |
| Timer do systemd, não um processo sempre aberto | Basta coletar de tempos em tempos, com custo mínimo parado |
| SQLite próprio | O journal apaga o passado; sem isso não há "antes" para comparar |
| CLI antes da interface | Prova as regras cedo e já é útil sozinha |
| D-Bus só na etapa 4 | A CLI não precisa dele |

Estrutura prevista:

```text
Verify/
├── crates/
│   ├── core/       regras puras, sem acesso ao sistema
│   ├── collector/  pacman, journal, systemd e SQLite
│   ├── cli/        comando de terminal
│   └── service/    D-Bus
├── app/            interface Flutter
├── fixtures/       logs reais, sem dados pessoais
└── docs/
```

## Etapas

Cada etapa termina com algo que funciona.

1. **Histórico.** A CLI lista as transações do `pacman.log`.
2. **Erros.** Coletor, SQLite, timer e agrupamento de mensagens.
3. **Suspeitos.** Regras, motivos e relatório. *A CLI já pode ser publicada.*
4. **Interface.** Serviço D-Bus, linha do tempo, detalhes e tema claro/escuro.
5. **Lançamento.** Pacote no AUR, README com GIF, CI e release.

## Pronto quando

- As transações listadas batem com a contagem do `pacman.log` real.
- Em cenários de quebra provocados numa máquina virtual, o pacote certo aparece entre os 3 suspeitos. O README
  publica o resultado, inclusive os erros.
- Num sistema sem mudanças, nenhum suspeito é inventado.
- Os testes rodam no CI com logs de exemplo, sem depender da máquina.
- O pacote instala e remove sem deixar serviço ativo.

## Riscos

| Risco | Resposta |
|---|---|
| Pouco histórico logo após instalar | Importar o que o journal tiver e mostrar desde quando há dados |
| Falsos suspeitos | Mostrar motivos, reduzir a confiança em transações grandes e aceitar "não sei" |
| Falha que não gera log | Dizer isso e mostrar só o que mudou |
| Dados pessoais em exemplos ou relatórios | Ocultar por padrão e revisar antes de publicar |
| "Verify" é um nome comum e difícil de achar em buscas | Conferir AUR, Flathub e GitHub antes de publicar; se preciso, usar um nome de pacote mais específico |

## Depois da versão 1

1. Reverter com confirmação, via snapper ou cache do pacman.
2. Explicação opcional por IA, limitada aos fatos coletados.
3. Aviso quando um erro novo surgir após uma atualização.
4. Outras distribuições.

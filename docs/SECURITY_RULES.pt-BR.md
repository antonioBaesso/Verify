# Segurança e proteção de dados

[Read in English](SECURITY_RULES.md)

## Segurança

O Verify lê dados que outros programas escrevem. Todo log é entrada não confiável.

1. Roda como usuário comum. Nunca pede nem usa administrador.
2. É somente leitura no sistema. Só grava na própria pasta de dados.
3. Programas externos são chamados direto, com argumentos separados e `--` antes de valores vindos de fora.
4. SQL sempre com parâmetros.
5. Caracteres de controle vindos de logs são neutralizados antes de ir ao terminal: uma mensagem pode conter
   sequências ANSI.
6. Leitura com limite: uma linha ou um log enorme não esgota a memória.
7. Dependência nova precisa de motivo, manutenção ativa e licença compatível.
8. A unidade do systemd usa as restrições que funcionarem no modo usuário (`NoNewPrivileges=`, por exemplo).

## Dados pessoais

Logs podem ter nome de usuário, nome da máquina, IPs, caminhos de arquivos, redes Wi-Fi e até senhas digitadas errado.

1. **Coletar o mínimo.** Só os campos usados por uma funcionalidade. Nada de guardar a linha inteira "por garantia".
2. **Guardar por tempo definido.** O prazo é documentado, e o que passa dele é apagado.
3. **Proteger.** Pasta com permissão `0700` e arquivos dela com `0600`, em `$XDG_STATE_HOME/verify`.
4. **Dar controle.** A pessoa consegue ver onde estão os dados e apagar tudo com um comando.
5. **Nada sai da máquina.** Sem rede, telemetria ou envio automático de erros.
6. **Ocultar antes de compartilhar.** O relatório troca dados pessoais por marcadores e mostra a prévia. Ocultação
   automática pode falhar, e a tela diz isso.
7. **Exemplos limpos.** Nada em `fixtures/` identifica pessoa ou máquina. Use `user`, `host` e `192.0.2.1`.

Estes princípios seguem a ideia de necessidade, transparência e segurança da LGPD. Não são um parecer jurídico.

## Ao desenvolver com IA

O que o Claude lê vai para o modelo. O hook pergunta antes de abrir o journal real; prefira os exemplos de `fixtures/`.

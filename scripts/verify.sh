#!/usr/bin/env bash
# Única definição de "está funcionando". Uso: verify.sh quick|full
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
MODO=${1:-quick}
[[ $MODO == quick || $MODO == full ]] || { echo "Uso: verify.sh quick|full"; exit 2; }
PATH="$PATH:$HOME/.cargo/bin"
LOG=$(mktemp)
trap 'rm -f "$LOG"' EXIT

passo() { # nome, comando...
  local nome=$1; shift
  if "$@" >"$LOG" 2>&1; then echo "ok    $nome"
  else echo "FALHA $nome"; tail -n 60 "$LOG"; exit 1; fi
}

passo "arquitetura" python3 scripts/check_arch.py
passo "dados pessoais e segredos" python3 scripts/check_dados.py --tudo
passo "harness: testes" python3 -m unittest discover -s .harness/tests
command -v cargo >/dev/null || { echo "FALHA cargo não encontrado. Instale: sudo pacman -S --needed rustup && rustup default stable"; exit 3; }
passo "formato" cargo fmt --check
passo "clippy" cargo clippy --locked --all-targets -- -D warnings
passo "testes" cargo test --locked
[ "$MODO" = full ] || exit 0

passo "compila em release" cargo build --locked --release
passo "lê o log de exemplo" cargo run -q --locked --release -- historico --log fixtures/pacman.log
if [ -r /var/log/pacman.log ]; then
  confere_log_real() {
    local esperado obtido
    # Conta pacotes, não transações: um log pode não ter registrado o início da primeira.
    esperado=$(grep -cE '\] \[ALPM\] (installed|reinstalled|removed|upgraded|downgraded) ' /var/log/pacman.log)
    obtido=$(cargo run -q --locked --release -- historico --todas --detalhes | grep -c '^    ')
    echo "log: $esperado, Verify: $obtido"
    [ "$esperado" = "$obtido" ]
  }
  passo "bate com o pacman.log real" confere_log_real
else echo "--    log real não conferido (sem /var/log/pacman.log)"; fi
if command -v cargo-audit >/dev/null; then passo "vulnerabilidades conhecidas" cargo audit
else echo "--    vulnerabilidades não conferidas (sem cargo-audit)"; fi

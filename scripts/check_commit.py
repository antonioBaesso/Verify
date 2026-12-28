#!/usr/bin/env python3
"""Valida a mensagem de commit. Uso: check_commit.py ARQUIVO"""
import re, sys
from pathlib import Path

TIPOS = "feat|fix|refactor|test|docs|chore|perf|style|build|ci"
FORMATO = re.compile(rf"^({TIPOS})(\([a-z0-9-]+\))?!?: \S.{{4,}}$")


def erro(mensagem):
    linhas = [l for l in mensagem.splitlines() if not l.startswith("#")]
    assunto = linhas[0].strip() if linhas else ""
    if re.match(r"^(Merge|Revert) ", assunto):
        return None
    if not FORMATO.match(assunto):
        return f"'{assunto}' foge do formato tipo(escopo): descrição. Tipos: {TIPOS.replace('|', ', ')}"
    if len(assunto) > 72:
        return f"assunto com {len(assunto)} caracteres (máximo 72)"
    return None


if __name__ == "__main__":
    if motivo := erro(Path(sys.argv[1]).read_text()):
        sys.exit(f"Commit recusado: {motivo}")

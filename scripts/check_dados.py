#!/usr/bin/env python3
"""Procura segredos e dados pessoais. Uso: check_dados.py --staged | --tudo
Nunca imprime o valor encontrado, só o arquivo, a linha e o tipo."""
import getpass, re, socket, subprocess, sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
MAX_BYTES = 2_000_000
UNIDADES = r"service|timer|socket|target|scope|slice|mount|path|device|swap"
SEMPRE = {
    "chave Anthropic": r"sk-ant-[A-Za-z0-9_-]{16,}",
    "chave Google": r"AIza[0-9A-Za-z_-]{35}",
    "token GitHub": r"(gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,})",
    "chave AWS": r"AKIA[0-9A-Z]{16}",
    "chave privada": r"-----BEGIN [A-Z ]*PRIVATE KEY-----",
    # Unidades como app@autostart.service parecem e-mail, mas não são.
    "e-mail": rf"\b[\w.+-]+@(?!(?:[\w-]+\.)*(?:{UNIDADES})\b)(?!(?:[\w-]+\.)*(?:example|noreply)\.)(?!noreply\b)"
              r"(?:[\w-]+\.)+[a-z]{2,}\b",
    "pasta pessoal": r"/home/(?!(?:usuario|user|pessoa)\b)[a-z_][\w.-]*",
}
# Só em exemplos de log: no código, 1.2.3.4 pode ser uma versão.
FIXTURES = {
    "IP": r"(?<![\w.:-])(?!127\.0\.0\.1|0\.0\.0\.0|192\.0\.2\.|198\.51\.100\.|203\.0\.113\.)(?:\d{1,3}\.){3}\d{1,3}(?![\w.-])",
    "endereço MAC": r"\b(?:[0-9a-fA-F]{2}:){5}[0-9a-fA-F]{2}\b",
    "ID de máquina ou boot": r"\b(?!0{32})[0-9a-f]{32}\b",
}


def identidade():
    """Nome do usuário e da máquina atuais, descobertos na hora para não ficarem no código."""
    nomes = {getpass.getuser(), socket.gethostname().split(".")[0]} - {"", "root", "localhost"}
    return {"nome do usuário ou da máquina": r"\b(?:" + "|".join(map(re.escape, sorted(nomes))) + r")\b"} if nomes else {}


def achar(nome, texto):
    regras = dict(SEMPRE)
    if "fixtures/" in nome:
        regras |= FIXTURES | identidade()
    return [f"{nome}:{texto.count(chr(10), 0, m.start()) + 1}: {tipo}"
            for tipo, padrao in regras.items() for m in re.finditer(padrao, texto)]


def git(*a):
    return subprocess.run(["git", *a], cwd=RAIZ, capture_output=True, check=True).stdout


def arquivos(modo):
    if modo == "--staged":
        nomes = git("diff", "--cached", "--name-only", "-z", "--diff-filter=ACMR")
    else:
        nomes = git("ls-files", "-co", "--exclude-standard", "-z")
    for nome in filter(None, nomes.decode().split("\0")):
        if modo == "--staged":
            yield nome, git("show", f":{nome}")
        elif (RAIZ / nome).is_file():
            yield nome, (RAIZ / nome).read_bytes()


def main(modo):
    achados = []
    for nome, dados in arquivos(modo):
        base = nome.rsplit("/", 1)[-1]
        if base.startswith(".env") and base != ".env.example" or base.endswith((".pem", ".key", ".sqlite", ".db", ".journal")):
            achados.append(f"{nome}: este tipo de arquivo não vai para o git")
        if len(dados) > MAX_BYTES:
            achados.append(f"{nome}: passa de 2 MB")
        achados += achar(nome, dados.decode(errors="replace"))
    print("\n".join(achados) or "dados ok")
    return bool(achados)


if __name__ == "__main__":
    if sys.argv[1:] not in (["--staged"], ["--tudo"]):
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1]))

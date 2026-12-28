#!/usr/bin/env python3
"""Busca local para dar contexto ao Claude: docs e código do Verify e manuais do Arch instalados aqui.
Usa SQLite FTS5 (BM25). Nada sai da máquina e não há modelo de embeddings.

Uso: rag.py buscar "termos" [--fonte projeto|arch] [-n 5]
     rag.py indexar"""
import argparse, os, re, sqlite3, subprocess, sys, unicodedata
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
BANCO = RAIZ / ".harness" / "run" / "rag.sqlite"
VERSAO = "1"
TEXTO = {".md", ".rs", ".toml", ".py", ".sh"}
MANUAIS = ["pacman.8", "pacman.conf.5", "alpm-hooks.5", "PKGBUILD.5", "makepkg.8", "vercmp.8", "journalctl.1",
           "systemd.journal-fields.7", "journald.conf.5", "systemctl.1", "systemd.unit.5", "systemd.service.5",
           "systemd.timer.5", "systemd.exec.5", "snapper.8"]
MAX_TRECHO = 50
VAZIAS = set("""a ao aos as com como da das de do dos e em entre essa esse esta este eu foi isso ja mais mas me meu minha na
nao nas no nos o os ou para pela pelo por porque quais qual quando que quem se sem ser seu sua tem um uma voce fazer faz
the and for with from what how why which this that are""".split())


def normal(texto):
    return "".join(c for c in unicodedata.normalize("NFD", texto.lower()) if not unicodedata.combining(c))


def termos(consulta):
    vistos = dict.fromkeys(re.findall(r"\w+", normal(consulta)))
    return [t for t in vistos if len(t) > 2 and t not in VAZIAS]


def dividir(texto, titulo_re):
    """Corta em títulos e em blocos de até MAX_TRECHO linhas. Devolve (linha, título, texto)."""
    titulo, inicio, bloco, cerca = "", 1, [], False
    for n, linha in enumerate(texto.splitlines(), 1):
        cerca ^= linha.startswith("```")
        m = titulo_re.match(linha) if titulo_re and not cerca else None
        if m or len(bloco) >= MAX_TRECHO:
            if any(l.strip() for l in bloco):
                yield inicio, titulo, "\n".join(bloco)
            bloco, inicio = [], n
        if m:
            titulo = m.group(1).strip()
        bloco.append(linha)
    if any(l.strip() for l in bloco):
        yield inicio, titulo, "\n".join(bloco)


def trechos_projeto():
    nomes = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "-z"], cwd=RAIZ,
                           capture_output=True, text=True, check=True).stdout.split("\0")
    for nome in filter(None, nomes):
        arquivo = RAIZ / nome
        if arquivo.suffix not in TEXTO or not arquivo.is_file() or nome.startswith(".harness/"):
            continue
        titulos = re.compile(r"#{1,6} (.+)") if arquivo.suffix == ".md" else None
        for linha, titulo, texto in dividir(arquivo.read_text(errors="replace"), titulos):
            yield "projeto", nome, linha, titulo, texto


def caminhos_manuais():
    for manual in MANUAIS:
        nome, secao = manual.rsplit(".", 1)
        r = subprocess.run(["man", "--locale=C", "-w", secao, nome], capture_output=True, text=True)
        if r.returncode == 0:
            yield nome, secao, r.stdout.splitlines()[0]


def trechos_arch(manuais):
    ambiente = {**os.environ, "MANWIDTH": "110", "MANROFFOPT": "-c", "MAN_KEEP_FORMATTING": ""}
    for nome, secao, _ in manuais:
        r = subprocess.run(["man", "--locale=C", secao, nome], capture_output=True, text=True, env=ambiente)
        texto = re.sub(r".\x08|\x1b\[[0-9;]*m", "", r.stdout)
        for linha, titulo, trecho in dividir(texto, re.compile(r"([A-Z][A-Z0-9 ,/_-]+)$")):
            yield "arch", f"{nome}({secao})", linha, titulo, trecho


def indexar():
    BANCO.parent.mkdir(parents=True, exist_ok=True)
    banco = sqlite3.connect(BANCO, timeout=10)
    with banco:
        banco.execute("CREATE TABLE IF NOT EXISTS meta(chave TEXT PRIMARY KEY, valor TEXT)")
        banco.execute("CREATE VIRTUAL TABLE IF NOT EXISTS trechos USING fts5(fonte UNINDEXED, caminho, linha UNINDEXED,"
                      " titulo, texto, tokenize=\"unicode61 remove_diacritics 2 tokenchars '_'\")")
        banco.execute("DELETE FROM trechos WHERE fonte = 'projeto'")
        inserir = "INSERT INTO trechos VALUES (?, ?, ?, ?, ?)"
        banco.executemany(inserir, trechos_projeto())
        try:
            manuais = list(caminhos_manuais())
        except FileNotFoundError:  # sem o comando man
            manuais = []
        # Os manuais só são relidos quando os pacotes deles mudam.
        chave = VERSAO + "|".join(f"{c}:{os.stat(c).st_mtime_ns}" for _, _, c in manuais if os.path.exists(c))
        atual = banco.execute("SELECT valor FROM meta WHERE chave = 'arch'").fetchone()
        if atual != (chave,):
            banco.execute("DELETE FROM trechos WHERE fonte = 'arch'")
            banco.executemany(inserir, trechos_arch(manuais))
            banco.execute("INSERT OR REPLACE INTO meta VALUES ('arch', ?)", (chave,))
    return banco


def buscar(consulta, fonte=None, limite=5, minimo=1):
    """Devolve (fonte, caminho, linha, título, texto). `minimo` é quantos termos diferentes o trecho deve ter."""
    palavras = termos(consulta)
    if len(palavras) < minimo or not palavras:
        return []
    banco = indexar()
    # O prefixo cobre plurais e conjugações simples.
    expressao = " OR ".join(f'"{p}"' + ("*" if len(p) > 4 else "") for p in palavras)
    linhas = banco.execute(
        "SELECT fonte, caminho, linha, titulo, texto FROM trechos WHERE trechos MATCH ? AND (? IS NULL OR fonte = ?)"
        " ORDER BY bm25(trechos, 0, 2, 0, 4, 1) LIMIT 40", (expressao, fonte, fonte)).fetchall()
    banco.close()
    bons = [l for l in linhas if sum(p in normal(f"{l[1]} {l[3]} {l[4]}") for p in palavras) >= minimo]
    return bons[:limite]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="acao", required=True)
    sub.add_parser("indexar")
    b = sub.add_parser("buscar")
    b.add_argument("consulta")
    b.add_argument("--fonte", choices=["projeto", "arch"])
    b.add_argument("-n", type=int, default=5)
    a = p.parse_args()
    if a.acao == "indexar":
        for fonte, total in indexar().execute("SELECT fonte, count(*) FROM trechos GROUP BY fonte"):
            print(f"{fonte}: {total} trechos")
        return
    achados = buscar(a.consulta, a.fonte, a.n)
    for fonte, caminho, linha, titulo, texto in achados:
        print(f"## [{fonte}] {caminho}:{linha} {titulo}\n{texto.strip()}\n")
    if not achados:
        sys.exit("Nada encontrado. Nos manuais do Arch, busque com termos em inglês.")


if __name__ == "__main__":
    main()

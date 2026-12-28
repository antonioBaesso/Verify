#!/usr/bin/env python3
"""Confere as regras de docs/ARQUITETURA.md que dá para automatizar. Uso: check_arch.py [RAIZ]"""
import re, sys, tomllib
from pathlib import Path

# Quem pode depender de quem, dentro do projeto.
CAMADAS = {
    "core": set(),
    "collector": {"core"},
    "cli": {"core", "collector"},
    "service": {"core", "collector"},
}
MAX_LINHAS = 400
REDE = {"reqwest", "hyper", "ureq", "curl", "isahc", "surf", "attohttpc", "minreq", "rustls", "native-tls", "openssl",
        "tungstenite", "quinn", "axum", "actix-web", "warp"}

MODULOS_IMPUROS = "fs|net|process|env|io|thread|os"
SO_CORE = [
    (rf"\bstd::({MODULOS_IMPUROS})\b", "core não acessa o sistema"),
    (rf"\bstd::\{{[^;]*\b({MODULOS_IMPUROS})\b", "core não acessa o sistema"),
    (r"\b(println|eprintln|print|eprint|dbg)!", "core não escreve na tela"),
    (r"\b(SystemTime|Instant)::now\b", "core recebe a hora como parâmetro"),
]
TODOS = [
    (r"\bstd::(net\b|\{[^;]*\bnet\b)", "a versão 1 não acessa a rede"),
    (r"\bunsafe\b", "unsafe é proibido"),
    (r"Command::new\(\s*\"(\S*/)?(sudo|su|doas|pkexec|run0)\"", "o Verify não eleva privilégios"),
    (r"Command::new\(\s*\"(\S*/)?(sh|bash|zsh|fish|dash)\"", "chame o programa direto, sem shell"),
]


def codigo(texto):
    """Tira o módulo de testes e os comentários, preservando o número das linhas."""
    texto = re.split(r"^#\[cfg\(test\)\]\s*\nmod ", texto, maxsplit=1, flags=re.M)[0]
    return re.sub(r"(?<!:)//.*", "", texto)


def erros(raiz):
    raiz, achados = Path(raiz), []
    for manifesto in sorted(raiz.glob("crates/*/Cargo.toml")):
        camada, pasta = manifesto.parent.name, manifesto.parent
        if camada not in CAMADAS:
            achados.append(f"crates/{camada}: camada fora de docs/ARQUITETURA.md")
            continue
        dados = tomllib.loads(manifesto.read_text())
        deps = set(dados.get("dependencies", {})) | set(dados.get("build-dependencies", {}))
        internas = {d.removeprefix("verify-") for d in deps if d.startswith("verify-")}
        for extra in sorted(internas - CAMADAS[camada]):
            achados.append(f"crates/{camada}/Cargo.toml: {camada} não pode depender de {extra}")
        regras = TODOS + (SO_CORE if camada == "core" else [])
        for arquivo in sorted((pasta / "src").rglob("*.rs")):
            nome, bruto = arquivo.relative_to(raiz), arquivo.read_text()
            if (total := len(bruto.splitlines())) > MAX_LINHAS:
                achados.append(f"{nome}: {total} linhas (máximo {MAX_LINHAS})")
            limpo = codigo(bruto)
            for padrao, motivo in regras:
                for m in re.finditer(padrao, limpo):
                    achados.append(f"{nome}:{limpo.count(chr(10), 0, m.start()) + 1}: {motivo}")
    trava = raiz / "Cargo.lock"
    if trava.exists():
        nomes = {p["name"] for p in tomllib.loads(trava.read_text()).get("package", [])}
        for nome in sorted(nomes & REDE):
            achados.append(f"Cargo.lock: {nome} acessa a rede, fora da versão 1")
    return achados


if __name__ == "__main__":
    lista = erros(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[1])
    print("\n".join(lista) or "arquitetura ok")
    sys.exit(bool(lista))

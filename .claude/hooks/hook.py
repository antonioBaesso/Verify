#!/usr/bin/env python3
"""Hooks do Claude Code. Saída 2 bloqueia e devolve o motivo ao Claude.
São uma proteção contra engano, não uma sandbox: um comando disfarçado pode passar."""
import hashlib, json, os, re, shutil, subprocess, sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[2]
RUN = RAIZ / ".harness" / "run"
sys.path.insert(0, str(RAIZ / "scripts"))
os.environ["PATH"] += f":{Path.home()}/.cargo/bin"

HARNESS = (".claude/", ".githooks/", ".github/", ".harness/", "scripts/", "CLAUDE.md", "docs/ESCOPO.md", "docs/ARQUITETURA.md",
           "docs/SEGURANCA.md")
INICIO = r"(?:^|[|;&(]\s*)(?:\w+=\S*\s+)*"
GIT = r"\bgit\b[^|;&\n]*\s"
NEGAR = [
    (INICIO + r"(sudo|su|doas|pkexec|run0)\b", "O projeto não usa administrador. Peça à pessoa para rodar."),
    (INICIO + r"(pacman|paru|yay)\s+(-\S+\s+)*(-[RUD]\w*|-S(?![a-z]*[silgp])\w*|--(sync|remove|upgrade|database))", "Não altere pacotes do sistema."),
    (INICIO + r"snapper\b[^|;&]*\b(undochange|rollback|delete|create|modify)\b", "Não altere snapshots."),
    (GIT + r"(filter-branch|update-ref)\b|" + GIT + r"push\b[^|;&]*\s(-f|--force)", "Não reescreva o histórico."),
    (GIT + r"reset\b[^|;&]*--hard|" + GIT + r"clean\b[^|;&]*\s-\w*f", "Isso apaga trabalho não salvo."),
    (GIT + r"[^|;&]*(--no-verify|core\.hooksPath)|" + GIT + r"commit\b[^|;&]*\s-[a-mo-z]*n[a-z]*\b", "Não pule as validações do git."),
    (r"\b(curl|wget)\b[^;&]*\|\s*(ba|z|da|fi)?sh\b", "Não execute script baixado da internet."),
    (r"\bcargo\s+(publish|yank|login)\b", "Publicar é decisão da pessoa."),
    (r"(^|[\s\"'=/<])\.env(?!\.example)\b", "Não leia nem escreva .env."),
    (r"\brm\s+(-\S+\s+)*[\"']?(/|~|\$HOME|\.\.|\.git\b|\.\s*$|\*)", "Remoção ampla demais ou fora do projeto."),
]
PERGUNTAR = [
    (GIT + r"(push|merge|rebase)\b|" + INICIO + r"gh\s", "Isso publica ou junta histórico."),
    (INICIO + r"systemctl\b[^|;&]*\s(start|stop|restart|enable|disable|mask|unmask|edit|daemon-reload)\b", "Isso altera serviços."),
    (r"\bjournalctl\b(?![^|;&]*--(list-boots|disk-usage|version|help))", "O journal pode ter dados pessoais, e a saída vai para o modelo."),
    (r"\bcargo\s+install\b", "Isso instala um programa na sua conta."),
    (r"(>>?|\btee\b[^|;&]*|\bsed\b[^|;&]*\s-i[^|;&]*|\b(rm|mv|cp|chmod|truncate|ln)\b[^|;&]*)\s*[\"']?(\./)?"
     r"(\.claude/|\.githooks/|\.github/|\.harness/(?!run/)|scripts/|CLAUDE\.md|docs/(ESCOPO|ARQUITETURA|SEGURANCA)\.md)", "Isso altera as regras do projeto."),
]


def bloquear(motivo):
    print(motivo, file=sys.stderr)
    sys.exit(2)


def responder(evento, **campos):
    print(json.dumps({"hookSpecificOutput": {"hookEventName": evento, **campos}}, ensure_ascii=False))


def perguntar(motivo):
    responder("PreToolUse", permissionDecision="ask", permissionDecisionReason=motivo)


def relativo(caminho):
    p = Path(caminho)
    p = (p if p.is_absolute() else RAIZ / p).resolve()
    return p.relative_to(RAIZ).as_posix() if p.is_relative_to(RAIZ) else None


def antes_bash(d):
    # O texto da mensagem de commit não é comando.
    cmd = re.sub(r"(-m|--message)[ =]?(\"(?:[^\"\\`$]|\\.)*\"|'[^']*')", r"\1 MSG", d["tool_input"].get("command", ""))
    for padrao, motivo in NEGAR:
        if re.search(padrao, cmd, re.M):
            bloquear("Bloqueado: " + motivo)
    for padrao, motivo in PERGUNTAR:
        if re.search(padrao, cmd, re.M):
            return perguntar(motivo)


def antes_arquivo(d):
    entrada = d["tool_input"]
    rel = relativo(entrada.get("file_path") or entrada.get("notebook_path") or ".")
    if rel is None:
        return  # fora do projeto valem as permissões normais
    if rel.rsplit("/", 1)[-1] == ".env" or rel.startswith(".git/"):
        bloquear(f"Bloqueado: {rel} não deve ser editado.")
    import check_dados
    novo = entrada.get("content") or entrada.get("new_string") or ""
    if achados := check_dados.achar(rel, novo):
        bloquear("Bloqueado, há dado pessoal ou segredo no texto novo:\n" + "\n".join(achados))
    if rel.startswith(HARNESS):
        perguntar(f"{rel} faz parte das regras do projeto.")


def depois_arquivo(d):
    rel = relativo(d["tool_input"].get("file_path") or ".")
    if rel is None or not rel.endswith((".rs", ".toml")):
        return
    if rel.endswith(".rs") and shutil.which("rustfmt"):
        r = subprocess.run(["rustfmt", "--edition", "2024", RAIZ / rel], capture_output=True, text=True)
        if r.returncode:
            bloquear("rustfmt não entendeu o arquivo:\n" + r.stderr[-2000:])
    import check_arch
    if achados := check_arch.erros(RAIZ):
        bloquear("Quebra de docs/ARQUITETURA.md:\n" + "\n".join(achados))


def inicio(_):
    ramo = subprocess.run(["git", "status", "-sb"], cwd=RAIZ, capture_output=True, text=True).stdout.strip()
    avisos = [] if shutil.which("cargo") else ["Rust não está instalado: os testes não vão rodar."]
    import rag
    rag.indexar().close()
    responder("SessionStart", additionalContext="\n".join(["Estado do git:", ramo, *avisos]))


def pedido(d):
    """RAG: aponta os trechos do projeto ligados ao pedido. O Claude abre o que precisar."""
    import rag
    achados = rag.buscar(d.get("prompt", "")[:2000], fonte="projeto", limite=3, minimo=2)
    if achados:
        linhas = [f"- {caminho}:{linha} {titulo}".rstrip() for _, caminho, linha, titulo, _ in achados]
        responder("UserPromptSubmit", additionalContext="Trechos do projeto talvez ligados ao pedido:\n" + "\n".join(linhas))


def impressao():
    """Identifica o conteúdo atual, para não repetir uma verificação que já passou."""
    nomes = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "-z"], cwd=RAIZ,
                           capture_output=True, text=True).stdout.split("\0")
    soma = hashlib.sha256()
    for nome in sorted(filter(None, nomes)):
        if (RAIZ / nome).is_file():
            soma.update(nome.encode() + b"\0" + (RAIZ / nome).read_bytes() + b"\0")
    return soma.hexdigest()


def parar(d):
    marca, atual = RUN / "verificado", impressao()
    if marca.exists() and marca.read_text() == atual:
        return
    r = subprocess.run(["./scripts/verify.sh", "quick"], cwd=RAIZ, capture_output=True, text=True)
    if r.returncode == 0:
        RUN.mkdir(parents=True, exist_ok=True)
        marca.write_text(atual)
    elif r.returncode == 3:
        print(json.dumps({"systemMessage": "Verify: os testes em Rust não rodaram, porque o cargo não está instalado."}))
    elif d.get("stop_hook_active"):  # já voltou uma vez: avisa a pessoa em vez de repetir sem fim
        print(json.dumps({"systemMessage": "Verify: a verificação continua falhando.\n" + r.stdout[-1500:]}))
    else:
        bloquear("A verificação falhou. Corrija ou explique o que impede:\n" + r.stdout[-6000:])


if __name__ == "__main__":
    ACOES = {"inicio": inicio, "pedido": pedido, "bash": antes_bash, "arquivo": antes_arquivo, "depois": depois_arquivo,
             "parar": parar}
    ACOES[sys.argv[1]](json.load(sys.stdin))

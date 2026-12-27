#!/usr/bin/env python3
"""Collect the help of many tools. Runs INSIDE a container without network (see contenedor.sh).

    recoger.py DESTINO herramienta [herramienta...]      (or `-` to read the names from stdin)

It never gives a tool a target: only -h, --help and `<sub-command> --help`; anything else has to be
written after `=` in the name (`hashcat =-hh`, `masscan =--help|--nmap`).
For each tool it leaves DESTINO/<tool>.json: {tool, path, version, how, text|parser, subs{}}.
"""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

AQUI = os.path.dirname(os.path.abspath(__file__))
ANSI = re.compile(r"\x1b\[[0-9;?]*[a-zA-Z]|\x1b\][^\x07]*\x07|\r")
SECCION = re.compile(r"^\s*(?:(?:available|main|core|other|additional|basic|management|all)\s+)*(?:sub-?)?commands?\b[^:]{0,40}:?\s*$", re.I)
NO_SUB = {"help", "completion", "version", "none", "options", "usage", "or", "and", "the"}


def corre(args, entorno=None, espera=25):
    env = dict(os.environ, TERM="dumb", NO_COLOR="1", COLUMNS="200", LINES="500", PAGER="cat", MANPAGER="cat", HOME="/tmp/casa")
    env.update(entorno or {})
    os.makedirs("/tmp/casa", exist_ok=True)
    try:
        r = subprocess.run(args, stdin=subprocess.DEVNULL, capture_output=True, timeout=espera, env=env, cwd="/tmp/casa")
    except subprocess.TimeoutExpired as e:
        return ANSI.sub("", ((e.stdout or b"") + b"\n" + (e.stderr or b"")).decode("utf-8", "replace"))
    except OSError as e:
        return "OSError %s" % e
    return ANSI.sub("", (r.stdout + b"\n" + r.stderr).decode("utf-8", "replace"))


def puntos(t):
    """How much a text looks like a help: lines that begin with an option."""
    return len(re.findall(r"^\s*(?:-{1,2}[A-Za-z0-9?]|/[a-z]+\b)", t, re.M)) * 3 + min(len(t.splitlines()), 40) * 0.2


def es_python(ruta):
    try:
        with open(ruta, "rb") as f:
            cab = f.read(4096)
    except OSError:
        return False
    if cab[:2] == b"#!" and b"python" in cab.split(b"\n")[0]:
        return True
    # Debian shell wrappers: `exec python3 /usr/share/...`
    return cab[:2] == b"#!" and re.search(rb"python3?\b|\.py\b", cab) is not None


def mejor(base, exactos=None):
    candidatos = []
    for a in exactos or (["--help"], ["-h"]):
        t = corre(base + a)
        candidatos.append((puntos(t), " ".join(a) or "(no arguments)", t))
    return max(candidatos, key=lambda c: c[0])


def subcomandos(t):
    res, dentro = [], False
    for l in t.splitlines():
        if SECCION.match(l) or re.match(r"^\s*(?:the )?commands? (?:are|available)", l, re.I):
            dentro = True
            continue
        if dentro:
            m = re.match(r"^\s{1,8}([a-z][a-z0-9_:-]*)(?:,\s*([a-z][a-z0-9_-]*))*(?:\s{2,}|\t|\s+-\s|:\s|$)", l)
            if m:
                if m.group(1).rstrip(":") not in NO_SUB:
                    res.append(m.group(1).rstrip(":"))
            elif l.strip() and not l.startswith((" ", "\t")):
                dentro = False
    return list(dict.fromkeys(res))


def baja(base, texto, hondo):
    """Help of each sub-command, two levels down."""
    subs = {}
    nombres = subcomandos(texto)[:80]
    if not nombres:
        return subs

    def una(n):
        t1 = corre(base + [n, "--help"])
        if puntos(t1) < 4:
            t2 = corre(base + ["help", n])
            t1 = max((t1, t2), key=puntos)
        d = {"text": t1}
        if hondo > 1 and t1.strip() != texto.strip():
            d["subs"] = baja(base + [n], t1, hondo - 1)
        return n, d

    with ThreadPoolExecutor(4) as ex:
        for n, d in ex.map(una, nombres):
            if d["text"].strip() != texto.strip():
                subs[n] = d
    return subs


def paquete(ruta):
    """Package, version, home page and summary, from dpkg or pacman."""

    def sale(*a):
        try:
            r = subprocess.run(a, capture_output=True, text=True, env=dict(os.environ, LC_ALL="C"))
        except OSError:
            return ""
        return r.stdout if r.returncode == 0 else ""

    p = sale("dpkg", "-S", os.path.realpath(ruta)) or sale("dpkg", "-S", ruta)
    if p:
        p = p.split(":")[0]
        v = (sale("dpkg-query", "-W", "-f", "${Version}|${Homepage}|${binary:Summary}", p).split("|", 2) + ["", "", ""])[:3]
        return {"package": p, "version": v[0], "home": v[1], "summary": v[2]}
    q = sale("pacman", "-Qqo", ruta).strip()
    if q:
        i = dict((l.partition(":")[0].strip(), l.partition(":")[2].strip()) for l in sale("pacman", "-Qi", q).splitlines())
        return {"package": q, "version": i.get("Version", ""), "home": i.get("URL", ""), "summary": i.get("Description", "")}
    return {}


def herramienta(linea, destino):
    # `tool` or `tool = help` / `tool =` : the exact words that print its help, when -h and --help do not.
    # Nothing else is ever run by default: some tools start working when called with no arguments.
    linea, igual, exacto = linea.partition("=")
    base = linea.split()
    exactos = [x.split() for x in exacto.split("|")] if igual else None
    nombre = base[0]
    ruta = shutil.which(nombre)
    if not ruta:
        return linea, "missing"
    d = {"tool": os.path.basename(nombre), "path": ruta}
    d.update(paquete(ruta))
    if es_python(ruta):
        for a in [e[0] for e in exactos or [] if e] + ["-h", "--help", None]:
            with tempfile.NamedTemporaryFile(suffix=".json", delete=False) as f:
                tmp = f.name
            corre(base + ([a] if a else []), {"NOSH_VOLCADO": tmp, "PYTHONPATH": os.path.join(AQUI, "gancho"), "PYTHONDONTWRITEBYTECODE": "1"}, 60)
            try:
                with open(tmp) as f:
                    d["parser"] = json.load(f)
                d["how"] = d["parser"]["lib"]
            except ValueError:
                pass
            os.unlink(tmp)
            if d.get("parser"):
                break
    if not d.get("parser"):
        pts, como, t = mejor(base, exactos)
        d["how"], d["text"], d["score"] = como, t, pts
        d["subs"] = baja(base, t, 2)
    with open(os.path.join(destino, d["tool"] + ".json"), "w") as f:
        json.dump(d, f, ensure_ascii=False, indent=1)
    return linea, "%s %s" % (d["how"], len(d.get("parser", {}).get("actions", [])) or "%d+%d" % (d.get("score", 0) // 3, len(d.get("subs", {}))))


if __name__ == "__main__":
    destino, nombres = sys.argv[1], sys.argv[2:]
    if nombres == ["-"]:
        nombres = [l.strip() for l in sys.stdin if l.strip() and not l.startswith("#")]
    os.makedirs(destino, exist_ok=True)
    with ThreadPoolExecutor(6) as ex:
        for n, r in ex.map(lambda x: herramienta(x, destino), nombres):
            print(n, "->", r, flush=True)

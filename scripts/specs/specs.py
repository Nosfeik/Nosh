#!/usr/bin/env python3
"""The specs, from the command line. Only the standard library.

  specs.py nueva RECOGIDA.json...      draft from what recoger.py or fuente.py left; if the spec exists, update it and keep what was reviewed
  specs.py ver HERRAMIENTA|RECOGIDA    the spec in short, one flag per line
  specs.py hoja HERRAMIENTA HOJA.txt   apply a review sheet (format in hoja.py)
  specs.py check [HERRAMIENTA...] [--ayuda CARPETA]
  specs.py indice                      rewrite specs/indice.json and specs/COBERTURA.md
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.dont_write_bytecode = True
import comun  # noqa: E402
import hoja as hojas  # noqa: E402
import revisar  # noqa: E402
from borrador import borrador  # noqa: E402

CATEGORIAS = {"web": "Web", "mobile": "Móvil", "recon": "Reconocimiento", "ad": "Active Directory", "network": "Red", "cracking": "Cracking", "wifi": "WiFi", "cloud": "Nube", "exploit": "Explotación", "reverse": "Reversing", "forensics": "Forense y esteganografía", "osint": "OSINT", "tunnel": "Túneles", "misc": "Otras"}


def ruta(n):
    return os.path.join(comun.TOOLS, n + ".json")


def memoria():
    m = {}
    for r in comun.todas():
        for f in hojas.flags_todos(comun.carga(r)):
            if f.get("es") and f.get("en"):
                m.setdefault(f["en"].lower().strip(" ."), f["es"])
    return m


def actualiza(vieja, nueva):
    """New flags from the tool, reviewed fields from the old spec. Returns (spec, new flags, gone flags)."""
    altas, bajas = [], []
    viejos = {r: a for r, a in comun.ambitos(vieja)}
    for r, a in comun.ambitos(nueva):
        v = viejos.get(r)
        if v is None:
            altas.append(" ".join(r))
            continue
        for k in ("es", "aliases"):
            if v.get(k):
                a[k] = v[k]
        if v.get("args"):
            a["args"] = v["args"]
        antes = {n: f for f in comun.flags_de(vieja, v) for n in f["names"]}
        vistos = set()
        for i, f in enumerate(a.get("flags", [])):
            w = next((antes[n] for n in f["names"] if n in antes), None)
            if w is None:
                altas.append(" ".join(r + (f["names"][0],)))
                continue
            vistos.add(id(w))
            a["flags"][i] = dict(f, **w, names=list(dict.fromkeys(w["names"] + f["names"])))
        bajas += [" ".join(r + (f["names"][0],)) for f in v.get("flags", []) if id(f) not in vistos]
    for k in ("aliases", "category", "tags", "en", "es", "home", "syntax", "complete", "note", "templates"):
        if vieja.get(k):
            nueva[k] = vieja[k]
    for k in ("license", "from"):
        if k in vieja["source"]:
            nueva["source"][k] = vieja["source"][k]
    nueva["status"] = "partial" if altas or vieja["status"] != "reviewed" else "reviewed"
    return nueva, altas, bajas


def corto(v):
    if not v:
        return "-"
    k = v["kind"] + (":" + v["purpose"] if v.get("purpose") else "")
    if v.get("choices"):
        k = "{" + ";".join(c["v"] for c in v["choices"])[:110] + "}"
    return k + "".join("|" + x for x in v.get("or", [])) + (v.get("list") or "") + ("?" if v.get("optional") else "") + (str(v["nargs"]) if v.get("nargs") else "") + ("~%s~" % v["default"] if v.get("default") else "") + ((" <%s>" % v["name"]) if v.get("name") else "")


def ver(s, es=False):
    vistas = set()

    def linea(f):
        l = " ".join([",".join(f["names"]), corto(f.get("value")) + ("*" if f.get("repeat") else ""), f.get("es", "") if es else f.get("en", "")])
        if l not in vistas:  # what several sub-commands share is shown once
            vistas.add(l)
            print(l)

    print("# %s [%s] %s | %s %s | %s" % (s["name"], s["syntax"], s.get("en"), s["source"].get("version"), s["source"]["from"], s["status"]))
    for n, fs in s.get("sets", {}).items():
        print("== conjunto", n)
        for f in fs:
            linea(f)
    for r, a in comun.ambitos(s):
        if r:
            print("== %s  %s  %s" % (" ".join(r), ",".join(a.get("aliases", [])), a.get("en", "")))
        for x in a.get("args", []):
            print("   (%s %s) %s" % (x["name"], corto(x), x.get("en", "")))
        for f in a.get("flags", []):
            linea(f)


def abre(x):
    if os.path.isfile(x):
        s, dudas = borrador(comun.carga(x))
        return s, dudas
    return comun.carga(ruta(x)), []


def nueva(rs):
    m = memoria()
    for r in rs:
        s, dudas = borrador(comun.carga(r))
        d = ruta(s["name"])
        if os.path.exists(d):
            s, altas, bajas = actualiza(comun.carga(d), s)
            if altas or bajas:
                print("%s: nuevos %s | ya no estan %s" % (s["name"], " ".join(altas) or "-", " ".join(bajas) or "-"))
        hojas.rellena(s, m)
        comun.guarda(s, d)
        for donde, l in dudas:
            print("  sin leer en %s%s: %s" % (s["name"], donde, l[:120]))


def tablas():
    d = os.path.join(comun.SPECS, "datos")
    return {x[:-5] for x in os.listdir(d) if x.endswith(".json")} if os.path.isdir(d) else set()


def nombres(specs):
    r = {}
    for s in specs:
        for n in [s["name"]] + s.get("aliases", []):
            r.setdefault(n, s)
    return r


def check(cuales, ayuda=None):
    esquema = comun.carga(os.path.join(comun.SPECS, "schema.json"))
    kinds, tb = comun.tipos(), tablas()
    specs = {r: comun.carga(r) for r in comun.todas()}
    todas = nombres(specs.values())
    mal, ids, dueno = 0, {}, {}
    for r, s in specs.items():
        for n in [s.get("name")] + s.get("aliases", []):
            if n in dueno:
                print("%s: el nombre %s ya es de %s" % (s["name"], n, dueno[n]))
                mal += 1
            dueno[n] = s["name"]
        for t in s.get("templates", []):
            if t["id"] in ids:
                print("%s: plantilla %s repetida en %s" % (s["name"], t["id"], ids[t["id"]]))
                mal += 1
            ids[t["id"]] = s["name"]
        if cuales and s["name"] not in cuales:
            continue
        e = revisar.valida(s, esquema, esquema)
        if os.path.basename(r) != s["name"] + ".json":
            e.append("el archivo no se llama como la herramienta")
        e = e or revisar.consigo(s, todas, kinds, tb)
        if comun.texto(s) != open(r, encoding="utf-8").read():
            e.append("no esta en el formato canonico (specs.py formato)")
        for x in e:
            print("%s: %s" % (s["name"], x))
        mal += len(e)
        a = ayuda and os.path.join(ayuda, s["name"] + ".json")
        if a and os.path.exists(a):
            f, b = revisar.contra_ayuda(s, comun.carga(a))
            if f or b:
                print("%s: en su ayuda y no aqui: %s | aqui y no en su ayuda: %s" % (s["name"], " ".join(f) or "-", " ".join(b) or "-"))
    print("%d specs, %d errores" % (len(specs), mal))
    return mal


def indice():
    filas, idx = [], []
    for r in comun.todas():
        s = comun.carga(r)
        ns = sum(1 for _ in comun.ambitos(s)) - 1
        fs = list(hojas.flags_todos(s))
        es = sum(1 for f in fs if f.get("es"))
        idx.append({"name": s["name"], "aliases": s.get("aliases", []), "category": s["category"], "en": s.get("en", ""), "es": s.get("es", ""), "flags": len(fs), "commands": ns, "templates": len(s.get("templates", [])), "status": s["status"], "complete": s["complete"]})
        filas.append((s, len(fs), ns, es))
    with open(os.path.join(comun.SPECS, "indice.json"), "w", encoding="utf-8") as f:
        f.write('{\n"schema":1,\n"tools":[\n' + ",\n".join(json.dumps(x, ensure_ascii=False, separators=(",", ":")) for x in idx) + "\n]\n}\n")
    tot = lambda st: [x for x in filas if x[0]["status"] == st]
    o = ["# Cobertura de las specs", "", "Lo escribe `scripts/specs/specs.py indice`; no se edita a mano.", ""]
    o.append("| | herramientas | flags | subcomandos | flags con texto en español | plantillas |\n|---|---:|---:|---:|---:|---:|")
    for st, n in (("reviewed", "revisadas"), ("partial", "a medias"), ("generated", "generadas")):
        t = tot(st)
        o.append("| %s | %d | %d | %d | %d | %d |" % (n, len(t), sum(x[1] for x in t), sum(x[2] for x in t), sum(x[3] for x in t), sum(len(x[0].get("templates", [])) for x in t)))
    o.append("| **total** | %d | %d | %d | %d | %d |" % (len(filas), sum(x[1] for x in filas), sum(x[2] for x in filas), sum(x[3] for x in filas), sum(len(x[0].get("templates", [])) for x in filas)))
    for c, titulo in CATEGORIAS.items():
        de = [x for x in filas if x[0]["category"] == c]
        if not de:
            continue
        o += ["", "## " + titulo, "", "| herramienta | flags | subcomandos | plantillas | estado | completa | fuente | licencia |", "|---|---:|---:|---:|---|---|---|---|"]
        for s, nf, ns, _ in de:
            src = s["source"]
            o.append("| %s | %d | %s | %s | %s | %s | %s %s | %s |" % (s["name"], nf, ns or "", len(s.get("templates", [])) or "", {"reviewed": "revisada", "partial": "a medias", "generated": "generada"}[s["status"]], "sí" if s["complete"] else "no", "+".join(src["from"]), src.get("version", ""), src.get("license", "?")))
    with open(os.path.join(comun.SPECS, "COBERTURA.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(o) + "\n")
    print(o[5:9])


def main(a):
    if not a:
        sys.exit(__doc__)
    c, r = a[0], a[1:]
    if c == "nueva":
        nueva(r)
    elif c == "ver":
        for x in [y for y in r if y != "--es"]:
            s, d = abre(x)
            ver(s, "--es" in r)
            for q in d:
                print("  ?? %s: %s" % q)
    elif c == "hoja":
        s = comun.carga(ruta(r[0]))
        with open(r[1], encoding="utf-8") as f:
            malas = hojas.aplica(s, f.read(), memoria())
        comun.guarda(s, ruta(r[0]))
        for m in malas:
            print("%s: %s" % (r[0], m))
    elif c == "formato":
        for x in comun.todas():
            comun.guarda(comun.carga(x), x)
    elif c == "check":
        ay = None
        if "--ayuda" in r:
            i = r.index("--ayuda")
            ay = r[i + 1]
            r = r[:i] + r[i + 2:]
        sys.exit(1 if check(r, ay) else 0)
    elif c == "indice":
        indice()
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])

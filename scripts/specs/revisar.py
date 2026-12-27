"""Checks: a spec against the schema, against itself, and against the tool's own help."""
import json
import os
import re
import shlex

import comun
from hoja import flags_todos

HUECO = re.compile(r"\{\{|\}\}|\{([a-z_]+)(?::([a-z]+))?(?:#([\w-]+))?(?:=([^{}]*))?\}")


# --- the part of JSON Schema that specs/schema.json uses
def valida(x, s, raiz, donde="$"):
    if "$ref" in s:
        s = raiz["$defs"][s["$ref"].rsplit("/", 1)[1]]
    e = []
    t = s.get("type")
    if t:
        ok = {"object": dict, "array": list, "string": str, "boolean": bool, "integer": int, "number": (int, float)}
        ts = t if isinstance(t, list) else [t]
        if not any(isinstance(x, ok[k]) and not (k in ("integer", "number") and isinstance(x, bool)) for k in ts):
            return ["%s: se esperaba %s" % (donde, t)]
    if "const" in s and x != s["const"]:
        e.append("%s: debe ser %r" % (donde, s["const"]))
    if "enum" in s and x not in s["enum"]:
        e.append("%s: %r no es un valor permitido" % (donde, x))
    if isinstance(x, str):
        if "pattern" in s and not re.search(s["pattern"], x):
            e.append("%s: %r no cumple %s" % (donde, x, s["pattern"]))
        if len(x) < s.get("minLength", 0) or len(x) > s.get("maxLength", 10**9):
            e.append("%s: largo %d" % (donde, len(x)))
    if isinstance(x, list):
        if len(x) < s.get("minItems", 0):
            e.append("%s: vacio" % donde)
        for i, y in enumerate(x):
            e += valida(y, s.get("items", {}), raiz, "%s[%d]" % (donde, i))
    if isinstance(x, dict):
        for k in s.get("required", []):
            if k not in x:
                e.append("%s: falta %s" % (donde, k))
        p, a = s.get("properties", {}), s.get("additionalProperties", True)
        for k, y in x.items():
            if k in p:
                e += valida(y, p[k], raiz, donde + "." + k)
            elif a is False:
                e.append("%s: campo desconocido %s" % (donde, k))
            elif isinstance(a, dict):
                e += valida(y, a, raiz, donde + "." + k)
    return e


SINTAXIS = None


def sintaxis(n):
    global SINTAXIS
    if SINTAXIS is None:
        SINTAXIS = comun.carga(os.path.join(comun.SPECS, "sintaxis.json"))["syntax"]
    return SINTAXIS[n]


def busca(spec, flags, palabra):
    """The flag a word of a command line stands for, or None."""
    sx = sintaxis(spec["syntax"])
    por = {}
    for f in flags:
        for n in f["names"]:
            por[n] = f
    for p in (palabra, palabra.split("=", 1)[0]):
        if p in por:
            return por[p]
        if sx["either_dash"] and p.startswith("-"):
            for q in ("-" + p.lstrip("-"), "--" + p.lstrip("-")):
                if q in por:
                    return por[q]
    pegados = [n for n, f in por.items() if "value" in f and palabra.startswith(n) and (f["value"].get("sep") == "glued" or sx["short_glued"] and len(n) == 2)]
    if pegados:
        return por[max(pegados, key=len)]
    if sx["cluster"] and re.match(r"^-[A-Za-z0-9]{2,}$", palabra):
        fs = [por.get("-" + c) for c in palabra[1:]]
        if all(fs):
            return fs[-1]
    if sx.get("scan_types") and re.match(r"^-s[A-Za-z]{2,}$", palabra) and all("-s" + c in por for c in palabra[2:]):
        return por["-s" + palabra[-1]]
    if sx["abbrev"] and palabra.startswith("--"):
        c = [n for n in por if n.startswith(palabra.split("=")[0])]
        if len(c) == 1:
            return por[c[0]]
    return None


def plantilla(t, spec, todas, kinds):
    e = []
    for m in HUECO.finditer(t["cmd"]):
        if m.group(1) and m.group(1) not in kinds:
            e.append("hueco de tipo desconocido {%s}" % m.group(1))
    resto = HUECO.sub("", t["cmd"])
    linea = HUECO.sub(lambda m: "HUECO" if m.group(1) else m.group(0)[0], t["cmd"])
    try:
        l = shlex.shlex(linea, posix=True, punctuation_chars="|;&<>()")
        l.whitespace_split, l.commenters = True, ""
        palabras = list(l)
    except ValueError as x:
        return e + ["no se puede partir: %s" % x]
    ordenes, actual = [], []
    for p in palabras:
        if re.match(r"^[|;&()]+$", p):
            ordenes.append(actual)
            actual = []
        else:
            actual.append(p)
    ordenes.append(actual)
    usa = False
    for o in ordenes:
        while o and (o[0] in ("sudo", "proxychains4", "proxychains", "-q", "time") or re.match(r"^\w+=", o[0])):
            o = o[1:]
        if not o:
            continue
        s = todas.get(o[0])
        if s is spec:
            usa = True
        if not s:
            continue
        amb, i = s, 1
        flags = comun.flags_de(s, s)
        globales = [f for f in flags if f.get("global")]
        while i < len(o):
            w = o[i]
            i += 1
            if w == "--" or w in "<>" or w.startswith((">", "<")):
                if w == "--":
                    break
                i += 1
                continue
            if w.startswith("-") and len(w) > 1 or w.startswith("/") and s["syntax"] == "slash":
                f = busca(s, flags, w)
                if not f:
                    if s.get("complete"):
                        e.append("%s no tiene %s" % (" ".join([s["name"]] + ([amb["name"]] if amb is not s else [])), w))
                    continue
                v = f.get("value")
                exacta = w in f["names"] or sintaxis(s["syntax"])["either_dash"] and "=" not in w
                if v and exacta and v.get("sep") not in ("=", "glued") and not v.get("optional"):
                    n = v.get("nargs", 1)
                    if isinstance(n, int):
                        i += n
                    else:
                        while i < len(o) and not o[i].startswith("-"):
                            i += 1
                continue
            h = [c for c in amb.get("commands", []) if w == c["name"] or w in c.get("aliases", [])]
            if h:
                amb = h[0]
                flags = comun.flags_de(s, amb) + globales
                globales = globales + [f for f in comun.flags_de(s, amb) if f.get("global")]
            elif any(a["kind"] == "command_line" for a in amb.get("args", [])):
                break
    if not usa:
        e.append("no usa la herramienta")
    if "{" in resto.replace("{{", "").replace("}}", "") and not re.search(r"\$\{|\{\{", t["cmd"]) and "{}" not in resto:
        e.append("llave suelta")
    return e


def consigo(spec, todas, kinds, tablas):
    e = []
    for ruta, a in comun.ambitos(spec):
        r = " ".join(ruta)
        fs = comun.flags_de(spec, a)
        vistos = {}
        for f in fs:
            for n in f["names"]:
                if n in vistos and vistos[n] is not f:
                    e.append("%s: %s esta dos veces" % (r, n))
                vistos[n] = f
        for f in fs:
            for k in ("excludes", "requires"):
                for n in f.get(k, []):
                    if n not in vistos:
                        e.append("%s: %s %s %s, que no existe" % (r, f["names"][0], k, n))
        for s in a.get("use", []):
            if s not in spec.get("sets", {}):
                e.append("%s: usa el conjunto %s, que no existe" % (r, s))
        cs = [n for c in a.get("commands", []) for n in [c["name"]] + c.get("aliases", [])]
        e += ["%s: subcomando %s repetido" % (r, n) for n in set(cs) if cs.count(n) > 1]
        for x in [f["value"] for f in fs if "value" in f] + a.get("args", []):
            if x["kind"] not in kinds:
                e.append("%s: tipo %s" % (r, x["kind"]))
            if x["kind"] == "enum" and not x.get("choices") and not x.get("table"):
                e.append("%s: enum sin opciones (%s)" % (r, x.get("name")))
            if x.get("table") and x["table"] not in tablas:
                e.append("%s: no hay tabla %s" % (r, x["table"]))
    if spec["status"] == "reviewed":
        sin = [f["names"][0] for f in flags_todos(spec) if not f.get("es") or not f.get("en")]
        if sin:
            e.append("revisada, pero sin texto: " + " ".join(sin))
    for t in spec.get("templates", []):
        e += ["plantilla %s: %s" % (t["id"], x) for x in plantilla(t, spec, todas, kinds)]
    return e


def contra_ayuda(spec, recogida):
    """Differences with what the tool itself prints. Two lists: missing in the spec, and only in the spec."""
    from borrador import borrador

    b, _ = borrador(recogida)
    faltan, sobran = [], []
    mios = {r: a for r, a in comun.ambitos(spec)}
    alias = {}
    for r, a in mios.items():
        for x in a.get("aliases", []) if r else []:
            alias[r[:-1] + (x,)] = r
    raiz_g = [f for f in comun.flags_de(spec, spec)]
    for r, a in comun.ambitos(b):
        m = mios.get(r) or mios.get(alias.get(r))
        if m is None:
            faltan.append("subcomando " + " ".join(r))
            continue
        tengo = {n for f in comun.flags_de(spec, m) + (raiz_g if r else []) for n in f["names"]}
        dice = {n for f in a.get("flags", []) for n in f["names"]}
        faltan += [" ".join(r + (n,)) for n in sorted(dice - tengo)]
        if dice:
            sobran += [" ".join(r + (n,)) for n in sorted({n for f in comun.flags_de(spec, m) for n in f["names"]} - dice)]
    return faltan, sobran

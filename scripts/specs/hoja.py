"""Review sheets: a person writes one line per flag, and this puts it into the spec.

    -u,--url  url            URL objetivo
    -w        wordlist:dirs* Wordlist, con palabra clave opcional || Wordlist path and keyword
    -of       {json=JSON;csv=CSV}  Formato de salida
    -v        -              Salida detallada
    -x        .              (. keeps the kind the draft guessed)

Kind: kind[:purpose][|other kinds]  then marks:  `,` list  `*` the flag repeats  `+` takes several words (`2`: two)
`?` value optional  `!` required flag  `@` accepts @file  `=` only --flag=value  `^` only glued (-T4)  `~def~` default
`?-x ...` applies only if the flag is there. Directives begin with `@`: see aplica(). A flag that is not in the draft is added (needs `|| English text`).
"""
import re

import comun

MARCAS = re.compile(r"^(?P<k>\{[^}]*\}|-|\.|table:[\w-]+|[a-z_0-9]+)(?::(?P<p>[a-z]+))?(?P<o>(?:\|[a-z_0-9]+)*)(?P<m>(?:[,*+?!@=^2-9]|~[^~]*~)*)$")


class Hoja(Exception):
    pass


def valor(txt, previo, tipos):
    m = MARCAS.match(txt)
    if not m:
        raise Hoja("tipo ilegible: " + txt)
    k, extra = m.group("k"), {}
    if k == "-":
        v = None
    elif k == ".":
        v = dict(previo) if previo else None
    elif k.startswith("{"):
        v = {"kind": "enum", "choices": []}
        for c in k[1:-1].split(";"):
            a, _, es = c.partition("=")
            es, _, en = es.partition("/")
            o = {"v": a.strip()}
            if en.strip():
                o["en"] = en.strip()
            if es.strip():
                o["es"] = es.strip()
            v["choices"].append(o)
    elif k.startswith("table:"):
        v = {"kind": "enum", "table": k[6:]}
    else:
        if k not in tipos:
            raise Hoja("no existe el tipo %s" % k)
        v = {"kind": k}
        if previo:
            for c in ("name", "optional", "nargs", "default", "list"):
                if c in previo:
                    v[c] = previo[c]
            if k == "enum" and "choices" in previo:
                v["choices"] = previo["choices"]
    if v is not None:
        if m.group("p"):
            v["purpose"] = m.group("p")
        o = [x for x in m.group("o").split("|") if x]
        for x in o:
            if x not in tipos:
                raise Hoja("no existe el tipo %s" % x)
        if o:
            v["or"] = o
    for x in re.findall(r"~[^~]*~|.", m.group("m")):
        if x == "*":
            extra["repeat"] = True
        elif x == "!":
            extra["required"] = True
        elif v is None:
            raise Hoja("marca %s sin valor" % x)
        elif x == ",":
            v["list"] = ","
        elif x == "+" or x.isdigit():
            v["nargs"] = "+" if x == "+" else int(x)
        elif x == "?":
            v["optional"] = True
        elif x == "@":
            v["at_file"] = True
        elif x == "=":
            v["sep"] = "="
        elif x == "^":
            v["sep"] = "glued"
        elif x.startswith("~"):
            v.pop("default", None)
            if x != "~~":
                v["default"] = x[1:-1]
    return v, extra


def textos(t):
    es, _, en = t.partition("||")
    return es.strip(), en.strip()


def aplica(spec, texto, memoria=None):
    """Changes `spec` in place. Returns the lines it could not use."""
    tipos, malas = comun.tipos(), []
    donde, conjunto = spec, None
    revisados = set()

    def lista():
        return spec.setdefault("sets", {}).setdefault(conjunto, []) if conjunto else donde.setdefault("flags", [])

    def busca(n):
        for f in lista():
            if n in f["names"]:
                return f

    for num, l in enumerate(texto.splitlines(), 1):
        l = l.rstrip()
        if not l or l.startswith("#"):
            continue
        try:
            if l.startswith("@"):
                d, _, r = l[1:].partition(" ")
                r = r.strip()
                if d in ("es", "en", "home", "category", "syntax", "note", "status"):
                    (donde if d in ("es", "en") else spec)[d] = r
                elif d == "tags":
                    spec["tags"] = r.split()
                elif d == "alias":
                    donde["aliases"] = r.split()
                elif d == "complete":
                    spec["complete"] = r in ("si", "yes", "true")
                elif d in ("license", "version", "from"):
                    spec["source"][d] = r.split(",") if d == "from" else r
                elif d == "drop":
                    for n in r.split():
                        f = busca(n)
                        if not f:
                            raise Hoja("no hay " + n)
                        lista().remove(f)
                elif d == "names":  # @names -a -a,--aa : the draft read the names wrong
                    a, b = r.split()
                    busca(a)["names"] = b.split(",")
                elif d in ("excludes", "requires"):
                    a, *b = r.split()
                    busca(a)[d] = b
                elif d == "mutex":
                    for a in r.split():
                        busca(a)["excludes"] = [x for x in r.split() if x != a]
                elif d == "global":
                    for a in r.split():
                        busca(a)["global"] = True
                elif d == "deprecated":
                    for a in r.split():
                        busca(a)["deprecated"] = True
                elif d == "group":
                    g, _, fs = r.partition(":")
                    for a in fs.split():
                        busca(a)["group"] = g.strip()
                elif d == "empty":  # nothing of the draft is good: write it all here
                    for k in ("flags", "args", "commands"):
                        donde.pop(k, None)
                elif d == "noargs":
                    donde["args"] = []
                elif d == "arg":
                    n, k, t = re.match(r"(\S+)\s+(\{[^}]*\}\S*|\S+)\s*(.*)$", r).groups()
                    v, ex = valor(k, None, tipos)
                    es, en = textos(t)
                    a = dict(v, name=n, es=es, en=en)
                    if ex.get("repeat") or a.get("nargs"):
                        a["repeat"] = True
                        a.pop("nargs", None)
                    viejo = [x for x in donde.get("args", []) if x["name"] == n]
                    if viejo:
                        a["en"] = en or viejo[0].get("en", "")
                        donde["args"][donde["args"].index(viejo[0])] = a
                    else:
                        donde.setdefault("args", []).append(a)
                elif d == "cmd":
                    conjunto, donde = None, spec
                    r, _, t = r.partition("|")
                    for n in r.split():
                        h = [c for c in donde.get("commands", []) if n == c["name"]]
                        if not h:
                            h = [{"name": n}]
                            donde.setdefault("commands", []).append(h[0])
                        donde = h[0]
                    es, en = textos(t)
                    if es:
                        donde["es"] = es
                    if en:
                        donde["en"] = en
                elif d == "dropcmd":
                    donde["commands"] = [c for c in donde["commands"] if c["name"] not in r.split()]
                elif d == "top":
                    conjunto, donde = None, spec
                elif d == "set":  # the flags that follow are shared; `@set name <- a b c` takes them out of those commands
                    n, _, cs = r.partition("<-")
                    conjunto = n.strip()
                    cs = [c for c in spec.get("commands", []) if c["name"] in cs.split()] if cs.strip() != "*" else spec["commands"]
                    if cs:
                        comunes = [f for f in cs[0].get("flags", []) if all(any(g["names"] == f["names"] and ("value" in g) == ("value" in f) for g in c.get("flags", [])) for c in cs)]
                        spec.setdefault("sets", {})[conjunto] = comunes
                        for c in cs:
                            ns = [f["names"] for f in comunes]
                            c["flags"] = [f for f in c.get("flags", []) if f["names"] not in ns]
                            c.setdefault("use", []).append(conjunto)
                elif d == "use":
                    donde.setdefault("use", []).extend(r.split())
                elif d == "tpl":  # id | tags | es | en | command
                    p = [x.strip() for x in r.split(" | ", 4)]
                    if len(p) != 5:
                        raise Hoja("plantilla: id | tags | es | en | comando")
                    spec.setdefault("templates", []).append({"id": p[0], "tags": p[1].split(), "es": p[2], "en": p[3], "cmd": p[4]})
                else:
                    raise Hoja("directiva desconocida @" + d)
                continue
            m = re.match(r"(\S+)\s+(\{[^}]*\}\S*|\S+)\s*(.*)$", l)
            if not m:
                raise Hoja("linea ilegible")
            ns, k, t = m.groups()
            solo_si = ns.startswith("?")  # `?-x ...`: only if the flag is there; for sheets many tools share
            ns = ns.lstrip("?").split(",")
            if any("*" in n for n in ns):
                raise Hoja("las marcas van en el tipo, no en el nombre")
            f = busca(ns[0]) or (busca(ns[1]) if len(ns) > 1 else None)
            es, en = textos(t)
            if not f and solo_si:
                continue
            if solo_si and id(f) in revisados:
                continue
            if not f:
                if not en:
                    raise Hoja("no esta en el borrador (y sin texto en ingles): " + ns[0])
                f = {"names": ns}
                lista().append(f)
            elif len(ns) > 1:
                f["names"] = ns
            v, extra = valor(k, f.get("value"), tipos)
            antes = {c["v"] for c in (f.get("value") or {}).get("choices", [])}
            ahora = {c["v"] for c in (v or {}).get("choices", [])}
            if antes and ahora and antes != ahora:
                malas.append("%d: %s: la ayuda dice %s y la hoja %s" % (num, ns[0], " ".join(sorted(antes - ahora)) or "-", " ".join(sorted(ahora - antes)) or "-"))
            if v is None:
                f.pop("value", None)
            else:
                f["value"] = v
            f.update(extra)
            if es:
                f["es"] = es
            if en:
                f["en"] = en
            revisados.add(id(f))
        except (Hoja, AttributeError, TypeError, ValueError, KeyError, IndexError) as e:
            malas.append("%d: %s   [%s]" % (num, l[:90], e))
    if memoria is not None:
        rellena(spec, memoria)
    return malas


def rellena(spec, memoria):
    """Spanish texts already written for the same English text in another tool."""
    for f in flags_todos(spec):
        if not f.get("es") and f.get("en") and memoria.get(f["en"].lower().strip(" .")):
            f["es"] = memoria[f["en"].lower().strip(" .")]


def flags_todos(spec):
    vistos = set()
    for _, a in comun.ambitos(spec):
        for f in a.get("flags", []):
            if id(f) not in vistos:
                vistos.add(id(f))
                yield f
    for fs in spec.get("sets", {}).values():
        yield from fs

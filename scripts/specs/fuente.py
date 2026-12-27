#!/usr/bin/env python3
"""Read a tool's flags from its source code, without running it.

    fuente.py CARPETA nombre [subruta]   -> the same JSON recoger.py writes, on stdout

Python: calls to add_argument / add_option / add_parser / click.option / typer.Option, by AST.
Go: flag, pflag (cobra), goflags and kingpin declarations. Ruby: OptionParser `on`. Rust: clap derive.
The code is only read as text: nothing in the folder is imported or executed.
"""
import ast
import json
import os
import re
import sys

SALTA = re.compile(r"(^|/)(tests?|testing|docs?|examples?|vendor|node_modules|\.git|third_party|build)(/|$)")


def archivos(raiz, ext):
    for d, ds, fs in os.walk(raiz):
        ds[:] = [x for x in ds if not SALTA.search(x + "/") and not os.path.islink(os.path.join(d, x))]
        for f in sorted(fs):
            r = os.path.join(d, f)
            if f.endswith(ext) and not os.path.islink(r) and os.path.getsize(r) < 3_000_000:
                yield r


def lee(r):
    with open(r, encoding="utf-8", errors="replace") as f:
        return f.read()


# ---------------------------------------------------------------- Python
def lit(n):
    """The value of a literal node; strings with % or + or f"" are joined as far as they can be read."""
    if n is None:
        return None
    try:
        return ast.literal_eval(n)
    except Exception:
        pass
    if isinstance(n, ast.JoinedStr):
        return "".join(v.value if isinstance(v, ast.Constant) else "…" for v in n.values)
    if isinstance(n, ast.BinOp):
        a, b = lit(n.left), lit(n.right)
        if isinstance(n.op, ast.Add) and isinstance(a, str) and isinstance(b, str):
            return a + b
        return a if isinstance(a, str) else None
    if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute) and n.func.attr in ("format", "strip", "dedent"):
        return lit(n.func.value) or (lit(n.args[0]) if n.args else None)
    if isinstance(n, ast.Name):
        return None
    return None


def raiz_nombre(n):
    while isinstance(n, (ast.Attribute, ast.Call)):
        n = n.value if isinstance(n, ast.Attribute) else n.func
        if isinstance(n, ast.Attribute) and isinstance(n.value, ast.Name) and n.value.id == "self":
            return "self." + n.attr
    return n.id if isinstance(n, ast.Name) else None


def accion(call, kw, grupo=None):
    nombres = [x for x in (lit(a) for a in call.args) if isinstance(x, str)]
    opc = [n for n in nombres if n.startswith("-")]
    pos = [n for n in nombres if not n.startswith("-")]
    act = kw.get("action")
    act = lit(act) if act is not None else "store"
    if not isinstance(act, str):
        act = "store"
    t = kw.get("type")
    t = t.id if isinstance(t, ast.Name) else (t.attr if isinstance(t, ast.Attribute) else (lit(t) if t is not None else None))
    ch = lit(kw.get("choices"))
    dv = lit(kw.get("default"))
    h = lit(kw.get("help"))
    n = lit(kw.get("nargs"))
    mv = lit(kw.get("metavar"))
    return {
        "names": opc,
        "dest": lit(kw.get("dest")) or (pos[0] if pos else None) or (max(opc, key=len).lstrip("-") if opc else None),
        "nargs": None if n is None else str(n),
        "action": act,
        "type": t,
        "choices": [str(c) for c in ch] if isinstance(ch, (list, tuple, set)) else None,
        "metavar": mv if isinstance(mv, str) else (" ".join(mv) if isinstance(mv, tuple) else None),
        "default": None if dv is None else str(dv),
        "help": h if isinstance(h, str) else None,
        "hidden": isinstance(kw.get("help"), ast.Attribute) and kw["help"].attr in ("SUPPRESS", "SUPPRESS_HELP"),
        "required": lit(kw.get("required")) is True,
        "group": grupo,
    }


def python(raiz, solo=None):
    """One parser per tool: commands by the variable their add_parser was assigned to."""
    top = {"lib": "argparse", "description": None, "actions": [], "excludes": [], "commands": [], "abbrev": True}
    grupos = {}  # click groups, by the name of their function
    for r in [solo] if solo else archivos(raiz, ".py"):
        try:
            arbol = ast.parse(lee(r))
        except (SyntaxError, ValueError):
            continue
        # a scope per function: the same variable name means another parser in another function
        for fn in [arbol] + [n for n in ast.walk(arbol) if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef))]:
            propios = []
            pila = list(ast.iter_child_nodes(fn))
            while pila:
                n = pila.pop(0)
                if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef)) :
                    continue
                propios.append(n)
                pila[:0] = list(ast.iter_child_nodes(n))
            de, titulo, excl = {}, {}, {}
            for n in propios:
                if isinstance(n, (ast.Assign, ast.With)):
                    if isinstance(n, ast.With):
                        it = n.items[0]
                        destino, v = it.optional_vars, it.context_expr
                    else:
                        destino, v = n.targets[0], n.value
                    nom = raiz_nombre(destino) if destino is not None else None
                    if isinstance(destino, ast.Attribute) and isinstance(destino.value, ast.Name):
                        nom = destino.value.id + "." + destino.attr
                    if isinstance(v, ast.Call) and isinstance(v.func, ast.Attribute) and nom:
                        kw = {k.arg: k.value for k in v.keywords if k.arg}
                        padre = raiz_nombre(v.func.value)
                        if v.func.attr == "add_parser" and v.args and isinstance(lit(v.args[0]), str):
                            c = {"name": lit(v.args[0]), "aliases": list(lit(kw.get("aliases")) or []), "help": lit(kw.get("help")) or lit(kw.get("description")), "parser": {"lib": "argparse", "actions": [], "excludes": [], "commands": []}}
                            (de.get(padre) or top)["commands"].append(c)
                            de[nom] = c["parser"]
                        elif v.func.attr in ("add_argument_group", "add_option_group"):
                            de[nom] = de.get(padre) or top
                            titulo[nom] = lit(v.args[0]) if v.args else lit(kw.get("title"))
                        elif v.func.attr == "add_mutually_exclusive_group":
                            de[nom] = de.get(padre) or top
                            titulo[nom] = titulo.get(padre)
                            excl[nom] = []
                            de[nom]["excludes"].append(excl[nom])
                        elif v.func.attr == "add_subparsers":
                            de[nom] = de.get(padre) or top
                    if isinstance(v, ast.Call) and nom and (getattr(v.func, "attr", None) or getattr(v.func, "id", "")).endswith(("ArgumentParser", "OptionParser")):
                        de[nom] = top
                        kw = {k.arg: k.value for k in v.keywords if k.arg}
                        top["description"] = top["description"] or lit(kw.get("description"))
                if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute) and n.func.attr in ("add_argument", "add_option"):
                    quien = raiz_nombre(n.func.value)
                    kw = {k.arg: k.value for k in n.keywords if k.arg}
                    a = accion(n, kw, titulo.get(quien))
                    if a["names"] or a["dest"]:
                        (de.get(quien) or top)["actions"].append(a)
                        if quien in excl and a["names"]:
                            excl[quien].append(a["names"][0])
        # click
        for fn in ast.walk(arbol):
            if not isinstance(fn, ast.FunctionDef):
                continue
            cmd, acts = None, []
            for d in fn.decorator_list:
                if not isinstance(d, ast.Call) or not isinstance(d.func, ast.Attribute):
                    continue
                kw = {k.arg: k.value for k in d.keywords if k.arg}
                if d.func.attr == "option" and d.args:
                    a = accion(d, kw)
                    if lit(kw.get("is_flag")) or lit(kw.get("count")):
                        a["nargs"] = "0"
                    if lit(kw.get("multiple")):
                        a["action"] = "append"
                    t = kw.get("type")
                    if isinstance(t, ast.Call) and getattr(t.func, "attr", "") == "Choice" and t.args and isinstance(lit(t.args[0]), (list, tuple)):
                        a["choices"] = [str(x) for x in lit(t.args[0])]
                    a["dest"] = a["dest"] or ""
                    if any("/" in x for x in a["names"]):
                        a["names"] = [y for x in a["names"] for y in x.split("/")]
                        a["nargs"] = "0"
                    acts.append(a)
                elif d.func.attr == "argument" and d.args:
                    acts.append(accion(d, kw))
                elif d.func.attr in ("command", "group"):
                    n0 = lit(d.args[0]) if d.args else lit(kw.get("name"))
                    padre, soy_grupo = raiz_nombre(d.func.value), d.func.attr == "group"
                    cmd = {"name": n0 or fn.name.replace("_", "-"), "help": lit(kw.get("help")) or (ast.get_docstring(fn) or "").strip().split("\n\n")[0], "aliases": []}
            if cmd:
                top["lib"] = "click"
                cmd["parser"] = {"lib": "click", "actions": list(reversed(acts)) and acts, "excludes": [], "commands": []}
                (grupos[padre] if padre in grupos else top)["commands"].append(cmd)
                if soy_grupo:
                    grupos[fn.name] = cmd["parser"]
    if top["lib"] == "click" and len(top["commands"]) == 1 and not top["actions"]:
        solo_cmd = top["commands"].pop()
        top.update(solo_cmd["parser"], description=solo_cmd["help"])
    # the same flag declared twice in the same parser (several scripts in one repo): keep the first
    def limpia(p):
        vistos, res = set(), []
        for a in p["actions"]:
            k = tuple(a["names"]) or ("pos", a["dest"])
            if k not in vistos:
                vistos.add(k)
                res.append(a)
        p["actions"] = res
        for c in p["commands"]:
            limpia(c["parser"])
    limpia(top)
    return top


# ---------------------------------------------------------------- Go
CAD = r'(?:"((?:[^"\\]|\\.)*)"|`([^`]*)`)'
GO = [
    # flagSet.StringVarP(&x, "long", "short", def, "help")  goflags, pflag
    ("P", re.compile(r"\.(\w+?)Var(?:EnumV|V)?P\(\s*(?:&[\w.\[\]()]+|\w[\w.]*)\s*,\s*" + CAD + r"\s*,\s*" + CAD + r"\s*,\s*(.*?),?\s*(?:fmt\.Sprintf\(\s*)?" + CAD, re.S)),
    ("p", re.compile(r"\.(\w+?)P\(\s*" + CAD + r"\s*,\s*" + CAD + r"\s*,\s*(.*?),\s*(?:fmt\.Sprintf\(\s*)?" + CAD, re.S)),
    ("V", re.compile(r"\.(\w+?)Var\(\s*(?:&[\w.\[\]()]+|\w[\w.]*)\s*,\s*" + CAD + r"\s*,\s*(.*?),?\s*(?:fmt\.Sprintf\(\s*)?" + CAD, re.S)),
    ("s", re.compile(r"\b(?:flag|flags|fs|\w*[Ff]lag[Ss]et|\w*[Ff]lags\(\)|\w*Cmd)\.(\w+)\(\s*" + CAD + r"\s*,\s*([^,\n]*?),\s*(?:fmt\.Sprintf\(\s*)?" + CAD, re.S)),
]
KINGPIN = re.compile(r"\.Flag\(\s*" + CAD + r"\s*,\s*" + CAD + r"\s*\)([^\n]*)")
TIPOS = {"string", "bool", "int", "float", "duration", "stringslice", "stringarray", "uint", "count", "runtimemap", "enum", "normalizedstringslice", "commaseparatedstringslice", "filenormalizedstringslice", "filestringslice", "int64", "uint16", "float64", "port", "ratelimitmap", "size", "enumslice", "callback", "dynamic", "intslice", "uint64", "func"}


def go(raiz, solo=None):
    top = {"lib": "goflag", "description": None, "actions": [], "excludes": [], "commands": []}
    vistos = set()
    for r in [solo] if solo else archivos(raiz, ".go"):
        if r.endswith("_test.go"):
            continue
        t = lee(r)
        if "goflags" in t:
            top["lib"] = "goflag"
        elif "spf13/cobra" in t or "spf13/pflag" in t:
            top["lib"] = "cobra"
        halladas = []
        for forma, p in GO:
            for m in p.finditer(t):
                g = m.groups()
                tipo = g[0].lower().removesuffix("var")
                if tipo not in TIPOS or len(m.group(0)) > 1500:
                    continue
                if forma in "Pp":
                    largo, corto, dv, h = g[1] or g[2], g[3] or g[4], g[5], g[6] or g[7]
                else:
                    largo, corto, dv, h = g[1] or g[2], None, g[3], g[4] or g[5]
                halladas.append((m.start(), largo, corto, tipo, dv, h))
        for _, largo, corto, tipo, dv, h in sorted(halladas, key=lambda x: x[0]):
            doble = top["lib"] == "cobra"
            nombres = ([("-" + corto)] if corto else []) + ([("--" if doble else "-") + largo] if largo else [])
            if not nombres or tuple(nombres) in vistos or not re.match(r"^[\w.-]+$", (largo or "") + (corto or "")):
                continue
            vistos.add(tuple(nombres))
            sw = tipo in ("bool", "count", "callback")
            d = (dv or "").strip().strip('"')
            top["actions"].append({"names": nombres, "dest": largo, "nargs": "0" if sw else None, "action": "append" if "slice" in tipo or "array" in tipo else "store", "type": "int" if tipo.startswith(("int", "uint")) else ("float" if tipo.startswith("float") else None), "choices": None, "metavar": None, "default": d if re.match(r"^[\w./:-]{1,30}$", d) and d not in ("nil", "0", "false", "true") and "options" not in d else None, "help": (h or "").replace('\\"', '"').replace("\\n", " "), "hidden": False, "required": False, "group": None})
        for m in KINGPIN.finditer(t):
            g = m.groups()
            top["lib"] = "getopt"
            corto = re.search(r"\.Short\('(.)'\)", g[4])
            top["actions"].append({"names": (["-" + corto.group(1)] if corto else []) + ["--" + (g[0] or g[1])], "dest": g[0], "nargs": "0" if ".Bool(" in g[4] else None, "action": "store", "type": None, "choices": None, "metavar": None, "default": None, "help": g[2] or g[3], "hidden": ".Hidden()" in g[4], "required": ".Required()" in g[4], "group": None})
    return top


# ---------------------------------------------------------------- Ruby
def ruby(raiz, solo=None):
    top = {"lib": "optionparser", "description": None, "actions": [], "excludes": [], "commands": []}
    for r in [solo] if solo else list(archivos(raiz, ".rb")) + list(archivos(raiz, "")):
        t = lee(r)
        for m in re.finditer(r"\.on\(?\s*((?:\s*(?:'(?:[^'\\]|\\.)*'|\"(?:[^\"\\]|\\.)*\"|[A-Z]\w+|\[[^\]]*\]|:\w+)\s*,?)+)", t):
            cad = re.findall(r"'((?:[^'\\]|\\.)*)'|\"((?:[^\"\\]|\\.)*)\"", m.group(1))
            cad = [a or b for a, b in cad]
            ops = [c for c in cad if c.startswith("-")]
            if not ops:
                continue
            nombres, meta = [], None
            for o in ops:
                n, _, mv = o.replace("=", " ").partition(" ")
                nombres.append(n)
                meta = meta or mv or None
            top["actions"].append({"names": nombres, "dest": None, "nargs": None if meta else "0", "action": "store", "type": None, "choices": None, "metavar": (meta or "").strip("<>[]") or None, "default": None, "help": " ".join(c for c in cad if not c.startswith("-")), "hidden": False, "required": False, "group": None})
    return top


# ---------------------------------------------------------------- Rust (clap derive)
def rust(raiz, solo=None):
    top = {"lib": "clap", "description": None, "actions": [], "excludes": [], "commands": []}
    for r in [solo] if solo else archivos(raiz, ".rs"):
        t = lee(r)
        for m in re.finditer(r"((?:^\s*///[^\n]*\n)*)\s*#\[(?:arg|clap|structopt)\(((?:[^()\[\]]|\([^()]*(?:\([^()]*\)[^()]*)*\)|\[[^\]]*\])*)\)\]\s*((?:^\s*///[^\n]*\n)*)\s*(?:pub(?:\([^)]*\))? )?(\w+)\s*:\s*([\w<>:, ]+),", t, re.M):
            doc, at, doc2, campo, tipo = m.groups()
            if not re.search(r"\b(short|long)\b", at):
                continue
            largo = re.search(r'\blong\s*=\s*"([^"]+)"', at)
            corto = re.search(r"\bshort\s*=\s*['\"](.)['\"]", at)
            nombres = []
            if re.search(r"\bshort\b", at):
                nombres.append("-" + (corto.group(1) if corto else campo[0]))
            if re.search(r"\blong\b", at):
                nombres.append("--" + (largo.group(1) if largo else campo.replace("_", "-")))
            h = re.search(r'\bhelp\s*=\s*"((?:[^"\\]|\\.)*)"', at)
            ayuda = h.group(1) if h else re.sub(r"\s*///\s?", " ", doc or doc2).strip()
            d = re.search(r'default_value(?:_t)?\s*=\s*"?([^",)]+)"?', at)
            top["actions"].append({"names": nombres, "dest": campo, "nargs": "0" if tipo.strip() in ("bool", "u8") and "default_value" not in at else None, "action": "append" if "Vec<" in tipo else "store", "type": "int" if re.search(r"\b[ui](8|16|32|64|size)\b", tipo) else None, "choices": None, "metavar": None, "default": d.group(1).strip() if d else None, "help": ayuda, "hidden": "hide = true" in at, "required": False, "group": None})
    return top


def extrae(carpeta, nombre, sub=None):
    raiz = os.path.join(carpeta, sub) if sub else carpeta
    solo = raiz if os.path.isfile(raiz) else None
    cand = [f(raiz, solo) for f in (python, go, ruby, rust) if not solo or {"python": ".py", "go": ".go", "ruby": ".rb", "rust": ".rs"}[f.__name__] == os.path.splitext(solo)[1]]
    cuenta = lambda p: len(p["actions"]) + sum(cuenta(c["parser"]) for c in p["commands"])
    p = max(cand, key=cuenta)
    return {"tool": nombre, "how": "source", "parser": p}, cuenta(p)


if __name__ == "__main__":
    d, n = extrae(*sys.argv[1:4])
    print(n, file=sys.stderr)
    json.dump(d, sys.stdout, ensure_ascii=False, indent=1)

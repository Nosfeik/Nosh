"""What the scripts share: where things are, how a spec is written to disk, the table of kinds."""
import json
import os

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SPECS = os.path.join(RAIZ, "specs")
TOOLS = os.path.join(SPECS, "tools")

ORDEN = ["schema", "name", "aliases", "category", "tags", "en", "es", "home", "syntax", "complete", "note", "sets", "use", "flags", "args", "commands", "templates", "source", "status"]
ORDEN_FLAG = ["names", "value", "repeat", "global", "required", "excludes", "requires", "deprecated", "group", "en", "es"]
ORDEN_VALOR = ["kind", "purpose", "name", "optional", "sep", "list", "nargs", "or", "at_file", "suffix", "min", "max", "default", "table", "choices"]


def tipos():
    with open(os.path.join(SPECS, "tipos.json"), encoding="utf-8") as f:
        return {k["kind"]: k for k in json.load(f)["kinds"]}


def _orden(d, orden):
    r = {k: d[k] for k in orden if k in d and d[k] not in (None, [], {}, "", False) or k in d and k in ("complete", "aliases")}
    for k in d:
        if k not in orden:
            raise KeyError("campo desconocido: %s" % k)
    return r


def _j(x):
    return json.dumps(x, ensure_ascii=False, separators=(",", ":"))


def flag_ordenado(f):
    f = _orden(f, ORDEN_FLAG)
    if "value" in f:
        f["value"] = _orden(f["value"], ORDEN_VALOR)
    return f


def _lista(xs, s):
    return "[]" if not xs else "[\n" + ",\n".join(s + "  " + _j(x) for x in xs) + "\n" + s + "]"


def _cuerpo(d, s):
    """Fields that hold flags or commands, one flag per line."""
    partes = []
    for k, v in d.items():
        if k == "flags":
            partes.append('"flags":' + _lista([flag_ordenado(f) for f in v], s))
        elif k == "templates":
            partes.append('"templates":' + _lista(v, s))
        elif k == "args":
            partes.append('"args":' + _lista([_orden(a, ["name"] + ORDEN_VALOR[:1] + ["optional", "repeat"] + [x for x in ORDEN_VALOR[1:] if x != "optional"] + ["en", "es"]) for a in v], s))
        elif k == "sets":
            partes.append('"sets":{\n' + ",\n".join("%s  %s:%s" % (s, _j(n), _lista([flag_ordenado(f) for f in fs], s + "  ")) for n, fs in v.items()) + "\n" + s + "}")
        elif k == "commands":
            partes.append('"commands":[\n' + ",\n".join(s + "  " + _bloque(_orden(c, ["name", "aliases", "en", "es", "use", "flags", "args", "commands"]), s + "  ") for c in v) + "\n" + s + "]")
        else:
            partes.append(_j(k) + ":" + _j(v))
    return partes


def _bloque(d, s):
    if not d.get("aliases"):
        d.pop("aliases", None)
    p = _cuerpo(d, s)
    simples = [x for x in p if "\n" not in x]
    grandes = [x for x in p if "\n" in x]
    return "{" + ",".join(simples) + ("," if simples and grandes else "") + (",\n" + s + " ").join([""] + grandes).lstrip(",") + "}" if grandes else "{" + ",".join(simples) + "}"


def texto(spec):
    return "{\n" + ",\n".join(_cuerpo(_orden(spec, ORDEN), "")) + "\n}\n"


def guarda(spec, ruta):
    t = texto(spec)
    json.loads(t)
    with open(ruta, "w", encoding="utf-8") as f:
        f.write(t)


def carga(ruta):
    with open(ruta, encoding="utf-8") as f:
        return json.load(f)


def todas():
    return sorted(os.path.join(TOOLS, x) for x in os.listdir(TOOLS) if x.endswith(".json"))


def ambitos(spec):
    """Every place that holds flags: (path, scope), the tool itself first."""
    yield (), spec
    pila = [((c["name"],), c) for c in spec.get("commands", [])]
    while pila:
        r, c = pila.pop(0)
        yield r, c
        pila[:0] = [(r + (x["name"],), x) for x in c.get("commands", [])]


def flags_de(spec, ambito):
    r = list(ambito.get("flags", []))
    for s in ambito.get("use", []):
        r += spec.get("sets", {}).get(s, [])
    return r

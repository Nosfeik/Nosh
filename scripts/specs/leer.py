"""Read the text of a --help and give back flags, positionals and sub-commands.

Formats it was written for: getopt by hand, argparse and optparse text, cobra/pflag, Go's flag,
projectdiscovery's goflags, clap, Ruby's OptionParser, popt (samba) and tables with `|` (hashcat).
What looks like a flag and could not be read goes to `dudas`, never silently away.
"""
import re

FLAG = r"--?[A-Za-z0-9?@#][\w.\[\]:+-]*?"
UN_FLAG = re.compile(r"(--?(?:\[no-?\])?[A-Za-z0-9?@#$!%&_][\w.:+-]*)")
METAVAR = re.compile(r"(\[=[^\]]*\]|\[<?[^\]]*>?\]|=?<[^>]*>(?:\.\.\.)?|=?\{[^}]*\}|=\"[^\"]*\"|=[^\s,]+)")
SEP = re.compile(r"\s*(?:,|\||/|\bor\b)\s*(?=-)|\s+(?=--?[A-Za-z])")
TIPOS_GO = {"string", "strings", "stringArray", "int", "ints", "uint", "uint8", "uint16", "uint32", "uint64", "int32", "int64", "float", "float32", "float64", "duration", "value", "string[]", "int[]", "bool", "bool[]", "size", "stringSlice", "intSlice", "count", "stringToString", "ip", "ipSlice", "ipNet", "file", "key=value"}
LINEA = re.compile(r"^(\s*)(?:\[\+?\*?\]\s*)?(--?(?:\[no-?\])?[A-Za-z0-9?@#$!%&_].*)$")
GRUPO = re.compile(r"^\s{0,4}([A-Z\[][^\n]{1,60}?)\]?:?\s*$")


def limpia(t):
    return re.sub(r"\s+", " ", t or "").strip()


def cabeza(resto):
    """`-u, --url <URL>` -> (names, metavar, rest of the line)."""
    nombres, meta, i = [], None, 0
    while True:
        m = UN_FLAG.match(resto, i)
        if not m:
            break
        n = m.group(1).rstrip(":.")
        i = m.start(1) + len(n)
        no = re.match(r"--\[no-?\](.+)", n)  # --[no-]color is two flags in one
        nombres += ["--" + no.group(1), "--no-" + no.group(1)] if no else [n]
        mv = METAVAR.match(resto, i)
        if mv:
            meta, i = mv.group(1), mv.end()
        else:
            # value after one space: <X>, [X], {a,b}, WORD or a Go type, when a gap or the end follows
            mv = re.match(r" (<[^>]*>(?:[:,/]?\S*)|\[[^\]]*\]|\{[^}]*\}|\"[^\"]*\")(\.\.\.)?", resto[i:])
            if not mv:
                mv = re.match(r" ([^\s,|-][^\s,]*(?: [^\s,|-][^\s]*){0,3}?)(?=\s{2,}|\t|\s*$|\s*[,|]\s*-|\s+or\s+-)", resto[i:])
                if mv and len(mv.group(1).split()) > 1 and not re.search(r"\s{2,}|\t", resto[i + mv.end():]) and resto[i + mv.end():].strip() == "" and mv.group(1).split()[0].lower() not in TIPOS_GO and not mv.group(1).split()[0].isupper():
                    mv = None  # a one-line description, not a value
            if not mv:
                mv = re.match(r" ([A-Z][A-Z0-9_:/.-]+)(?= )", resto[i:])
            if not mv:
                w = re.match(r" (\S+)(?=\s)", resto[i:])
                if w and w.group(1) in TIPOS_GO:
                    mv = w
            if mv:
                meta, i = mv.group(1), i + mv.end()
        s = SEP.match(resto, i)
        if not s:
            break
        if not re.match(r"\s*(,|\||/|or\b)", resto[i:]) and re.match(r"\s{2,}|\t", resto[i:]) and not re.match(r"\s+--", resto[i:]):
            break
        i = s.end()
    return nombres, meta, resto[i:]


def quita_meta(m):
    if m is None:
        return None, False
    op = m.startswith("[")
    m = m.strip()
    if op and m.endswith("]"):
        m = m[1:-1]
    m = m.lstrip("=").strip()
    if m.startswith("<") and m.endswith(">"):
        m = m[1:-1]
    return m.strip('"') or None, op


def lee(texto):
    flags, dudas, grupo = [], [], None
    lineas = texto.expandtabs(8).splitlines() if "\t" not in texto else [l.replace("\t", "    ") for l in texto.splitlines()]
    i = 0
    while i < len(lineas):
        l = lineas[i]
        m = LINEA.match(l)
        if not m or l.strip().startswith(("---", "-->")) or re.match(r"^\s*- ", l):
            g = GRUPO.match(l)
            if g and (l.rstrip().endswith((":", "]")) or g.group(1).isupper()) and not l.strip().lower().startswith("usage"):
                grupo = g.group(1).strip(" :[]").capitalize() if g.group(1).isupper() else g.group(1).strip(" :[]")
            i += 1
            continue
        sangria, cuerpo = len(m.group(1)), m.group(2)
        if cuerpo.count(" | ") >= 2 or re.search(r"\S\s+\|\s", cuerpo) and "|" in cuerpo and not re.match(r"^\S+ ?\| ?-", cuerpo):
            c = [x.strip() for x in cuerpo.split("|")]
            nombres, meta, _ = cabeza(c[0])
            if len(c) > 2:
                meta, desc = c[1] or None, c[2]
            else:
                desc = c[-1]
            j = i + 1
        else:
            nombres, meta, desc = cabeza(cuerpo)
            j = i + 1
            col = len(l) - len(desc.lstrip()) if desc.strip() else None  # where the descriptions begin
            trozos = [desc.lstrip(" :\t-").strip() if desc.strip() not in ("-",) else ""]
            vacias = 0
            while j < len(lineas):
                s = lineas[j]
                if not s.strip():
                    # clap puts `[possible values: ...]` in another paragraph: go on if it is as deep as the text
                    k = j + 1
                    if any(trozos) or vacias:
                        if col is None or k >= len(lineas) or not lineas[k].strip() or len(lineas[k]) - len(lineas[k].lstrip()) < max(col, sangria + 2) or LINEA.match(lineas[k]):
                            break
                        trozos.append("\f")
                    vacias += 1
                    j += 1
                    continue
                ind = len(s) - len(s.lstrip())
                if ind <= sangria or LINEA.match(s) and ind < (col - 1 if col is not None else sangria + 5):
                    break
                col = ind if col is None else col
                trozos.append(s.strip())
                j += 1
            desc = "\f".join(limpia(t) for t in " ".join(t for t in trozos if t).split("\f"))
        if not nombres:
            dudas.append(l.strip())
            i += 1
            continue
        mv, op = quita_meta(meta)
        if mv in ("bool",):
            mv = None
        flags.append({"names": nombres, "metavar": mv, "optional": op, "help": re.sub(r"[ \t]+", " ", desc).strip(), "group": grupo})
        i = j
    # the same flag in two places: one entry, with the longer text
    vistos, res = {}, []
    for f in flags:
        v = next((vistos[n] for n in f["names"] if n in vistos), None)
        if v is None:
            f["names"] = list(dict.fromkeys(f["names"]))
            res.append(f)
            v = f
        else:
            if len(f["help"]) > len(v["help"]):
                v["help"] = f["help"]
            v["metavar"] = v["metavar"] or f["metavar"]
            v["names"] += [n for n in dict.fromkeys(f["names"]) if n not in vistos]
        for n in f["names"]:
            vistos.setdefault(n, v)
    return res, dudas


def subcomandos(texto):
    from recoger import SECCION, NO_SUB  # same rule as the collector

    res, dentro = [], False
    for l in texto.splitlines():
        if SECCION.match(l) or re.match(r"^\s*(?:the )?commands? (?:are|available)", l, re.I):
            dentro = True
            continue
        if dentro:
            m = re.match(r"^\s{1,8}([a-z][a-z0-9_:-]*)((?:,\s*[a-z][a-z0-9_-]*)*)(?:\s{2,}|\t|\s+-\s|:\s|$)(.*)", l)
            if m:
                n = m.group(1).rstrip(":")
                if n not in NO_SUB:
                    res.append((n, [x.strip() for x in m.group(2).split(",") if x.strip()], limpia(m.group(3))))
            elif l.strip() and not l.startswith((" ", "\t")):
                dentro = False
    return res

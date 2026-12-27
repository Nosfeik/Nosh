"""From what recoger.py collected to a draft spec: names, values, choices and a first guess of each kind."""
import re

import leer

# (where to look, pattern, kind). First hit wins. n = flag names without dashes, m = metavar, d = description
REGLAS = [
    ("n", r"^(url|target-?url|u-url|uri|base-?url)$", "url"),
    ("n", r"^(lhost|callback-?ip|listen-?ip|local-?ip|bind-?ip)$", "lhost"),
    ("n", r"^(lport|local-?port|listen-?port)$", "lport"),
    ("n", r"^(dc-?ip|dc-?host|kdc-?host|domain-?controller)$", "dc"),
    ("n", r"^(ns|nameserver|dns-?server|dns-?ip|name-?server|resolver|dns-?tcp-?server)$", "resolver"),
    ("n", r"^(resolvers|dns-?resolvers|r-file)$", "file"),
    ("n", r"^(proxy|http-?proxy|socks5?-?proxy|replay-?proxy|proxy-?url|x-?proxy|https-?proxy)$", "proxy"),
    ("n", r"^(user-?agent|useragent|agent)$", "user_agent"),
    ("n", r"^(headers?|custom-?headers?)$", "header"),
    ("n", r"^(cookies?|cookie-?string)$", "cookie"),
    ("n", r"^(method|http-?method|x-method)$", "method"),
    ("n", r"^(data|body|post-?data|d-data|raw-?data)$", "body"),
    ("n", r"^(aes-?key|aes)$", "aeskey"),
    ("n", r"^(hashes|nthash|nt-?hash|ntlm|ntlm-?hash|hash-nt)$", "nthash"),
    ("n", r"^(api-?key|apikey|token|auth-?token|access-?token|secret|api-?token|bearer|jwt|session-?token|secret-?key)$", "token"),
    ("n", r"^(password|pass|passwd|bind-?pw|p-password|http-?pass(word)?|proxy-?pass(word)?)$", "password"),
    ("n", r"^(user|username|login|usr|bind-?user|http-?user|proxy-?user|user-?name)$", "user"),
    ("n", r"^(domain|dom|d-domain|realm|target-?domain|domains)$", "domain"),
    ("n", r"^(interface|iface|dev|nic|adapter)$", "interface"),
    ("n", r"^(wordlists?|dict|dictionary|wordlist-?file)$", "wordlist"),
    ("n", r"^(user-?list|users-?file|usersfile|user-?file|usernames)$", "userlist"),
    ("n", r"^(pass-?list|passwords|password-?file|passwords-?file|pass-?file|password-?list)$", "passlist"),
    ("n", r"^(output|out|outfile|output-?file|o-out|outputfile|output-?path|log-?file|logfile|save|write|out-?file|json-?file)$", "outfile"),
    ("n", r"^(output-?dir|outdir|out-?dir|output-?directory|save-?dir|srd|store-?resp-?dir)$", "outdir"),
    ("n", r"^(config|config-?file|conf|cfg)$", "config"),
    ("n", r"^(timeout|delay|wait|sleep|interval|max-?time|connect-?timeout|time-?limit|jitter|retry-?delay|time-?sec|conn-?timeout)$", "duration"),
    ("n", r"^(threads?|concurrency|workers|parallel|rate|rate-?limit|rl|retries|max-?retries|depth|max-?depth|count|limit|level|size|verbosity|num.*|max-?.*|min-?.*|tasks)$", "int"),
    ("n", r"^(ports|port-?range)$", "ports"),
    ("n", r"^(r?port|port-?number|dport|target-?port|listen-?port|smb-?port)$", "port"),
    ("n", r"^(extensions?|exts?|x-ext)$", "extensions"),
    ("n", r"^(host|hostname|rhost|target-?ip|server|target-?host|remote-?host|gateway|gc)$", "host"),
    ("n", r"^(targets?|hosts?)$", "target"),
    ("n", r"^(match-?codes?|filter-?codes?|status-?codes?(-?blacklist)?|mc|fc|exclude-?status|filter-?status|include-?status)$", "status"),
    ("n", r"^(regex|pattern|match-?regex|filter-?regex|grep|exclude-?regex|include-?regex)$", "regex"),
    ("n", r"^(cert|certificate|client-?cert|cert-?file|pfx|cert-?pfx|ca-?cert|cert-?pem|cacert)$", "cert"),
    ("n", r"^(key|key-?file|client-?key|private-?key|identity-?file|cert-?key|ssh-?key|pem-?key)$", "keyfile"),
    ("n", r"^(script|scripts)$", "script"),
    ("n", r"^(request|request-?file|raw-?request|requestfile)$", "request"),
    ("n", r"^(spn)$", "spn"), ("n", r"^(sid|domain-?sid|object-?sid)$", "sid"), ("n", r"^(dn|base-?dn|target-?dn|naming-?context|search-?base)$", "dn"),
    ("n", r"^(ldap-?filter|filter-?ldap)$", "ldap_filter"), ("n", r"^(group|groups)$", "group"), ("n", r"^(computer|computer-?name|machine)$", "computer"),
    ("n", r"^(share|share-?name)$", "share"), ("n", r"^(region|aws-?region)$", "region"), ("n", r"^(profile|aws-?profile)$", "profile"), ("n", r"^(bucket)$", "bucket"),
    ("n", r"^(bssid|mac|mac-?address)$", "mac"), ("n", r"^(essid|ssid)$", "essid"), ("n", r"^(channel|channels)$", "channel"),
    ("n", r"^(email|mail)$", "email"), ("n", r"^(modules?)$", "module"), ("n", r"^(payload|payloads)$", "payload"), ("n", r"^(cve|cves)$", "cve"),
    ("n", r"^(command|cmd|exec|execute)$", "command"), ("n", r"^(tags?|exclude-?tags|include-?tags)$", "tags"), ("n", r"^(param|params|parameter|parameters)$", "param"),
    ("n", r"^(date|start-?date|end-?date|since|until)$", "date"), ("n", r"^(package|package-?name)$", "package"), ("n", r"^(serial|device)$", "device"),
    ("n", r"^(pcap|pcap-?file)$", "pcap"), ("n", r"^(filter|expression|query)$", "filter"), ("n", r"^(format|output-?format|template)$", "format"),
    ("m", r"^(url|uri|https?://.*)s?$", "url"), ("m", r"^(ip|ipaddr|ip.?address)$", "ip"), ("m", r"^(lhost)$", "lhost"), ("m", r"^(port|rport)$", "port"), ("m", r"^(ports|port.?range|portlist)$", "ports"),
    ("m", r"^(domain|fqdn)$", "domain"), ("m", r"^(user|username|login)$", "user"), ("m", r"^(pass|password)$", "password"), ("m", r"^(wordlist|dict(ionary)?)$", "wordlist"),
    ("m", r"^(dir|directory|folder|path.?dir)$", "dir"), ("m", r"^(regex|pattern|regexp)$", "regex"), ("m", r"^(cidr|netmask)$", "cidr"), ("m", r"^(iface|interface)$", "interface"),
    ("m", r"^(target|targets)$", "target"), ("m", r"^(hosts?|hostname|server)$", "host"), ("m", r"^(duration|sec(onds)?|time|ms|milliseconds|time.*)$", "duration"), ("m", r"^(cmd|command)$", "command"),
    ("m", r"^(date|timestamp)$", "date"), ("m", r"^(size|bytes)$", "size"), ("m", r"^(header)$", "header"), ("m", r"^(proxy)$", "proxy"),
    ("d", r"\b(list|file) (of|containing|with) (the )?(target|host|url|domain|ip)s?\b|\bfile containing (list of )?(targets|hosts|urls|domains|ips)", "targetlist"),
    ("d", r"\b(write|save|store|log|dump|export|output)\w* .{0,40}\b(to|in|into|as) (a |the |an )?(specified |given |output |json |csv |text |log )*file\b|\boutput file\b|\bfile to (write|save|store|output)", "outfile"),
    ("d", r"\boutput (directory|folder)\b|\bdirectory to (write|save|store|output)|\b(directory|folder) (where|to) .{0,20}(save|store|written|output)", "outdir"),
    ("d", r"\bwordlist\b", "wordlist"), ("m", r"^(file|filename|path|filepath|.*\.txt|.*_?file)$", "file"), ("d", r"\b(file|path) (containing|with|to (read|load|use))\b|\b(from|input) (a |the )?file\b", "file"),
    ("d", r"\b(directory|folder)\b", "dir"),
    ("d", r"\bin (milli)?seconds\b|\bseconds\b", "duration"), ("d", r"\bcomma.separated list of (status|http|response) codes|\bstatus codes?\b", "status"), ("d", r"\bregex|regular expression\b", "regex"),
    ("d", r"\bfile\b", "file"), ("d", r"\burls?\b", "url"),
    ("m", r"^(n|num|number|int|ints|uint\d*|int\d*|integer|count|nb|x)$", "int"), ("m", r"^(float\d*)$", "float"), ("m", r"^(string|strings|str|text|value|word)$", "text"),
]
REGLAS = [(d, re.compile(p, re.I), k) for d, p, k in REGLAS]
VACIOS = {"int": "int", "float": "float", "Path": "file", "path": "file", "INT": "int", "integer": "int", "INTEGER": "int", "FLOAT": "float", "filename": "file"}


def adivina(nombres, meta, desc, tipo=None):
    largos = [n.lstrip("-").lower() for n in nombres if len(n.lstrip("-")) > 1] or [n.lstrip("-") for n in nombres]
    if tipo in ("int", "integer", "INT", "INTEGER"):
        for n in largos:
            if re.match(r".*port$", n):
                return "port"
            if re.match(r"^(timeout|delay|wait|sleep|interval|jitter)$", n):
                return "duration"
        return "int"
    if tipo in ("float", "FLOAT"):
        return "duration" if any(re.match(r"timeout|delay|sleep|wait|jitter", n) for n in largos) else "float"
    for donde, p, k in REGLAS:
        if donde == "n" and any(p.match(n) for n in largos) or donde == "m" and meta and p.match(meta.strip("<>[]")) or donde == "d" and p.search(desc or ""):
            return k
    return "text"


DEF = [re.compile(p, re.I) for p in (r"\s*[\(\[]\s*(?:the )?defaults?(?: value)?(?: is| to|:|=)?\s*[:=]?\s*\"?'?([^()\[\]\"]*?)'?\"?\s*[\)\]]", r"[;,.]?\s*\bdefaults?(?: is| to|:| =|=)\s*\"?([^\s\"]+?)\"?\.?$")]
OPC = [re.compile(p, re.I) for p in (r"\s*\[possible values: ([^\]]+)\]", r"\s*[\(\[]\s*(?:one of|choices|options|possible values|valid values|allowed values|supported)[: ]+([^()\[\]]+)[\)\]]")]


def descripcion(d):
    """One clean line, and what was hidden in it: default and choices."""
    d, _, resto = (d or "").partition("\f")
    d, resto = leer.limpia(d), leer.limpia(resto)
    por_defecto = opciones = None
    for p in OPC:
        m = p.search(resto)
        if m and not p.search(d):
            opciones = [x.strip(" '\"`") for x in re.split(r"[,|/]| or ", m.group(1)) if x.strip(" '\"`")]
            break
        m = p.search(d)
        if m:
            opciones = [x.strip(" '\"`") for x in re.split(r"[,|/]| or ", m.group(1)) if x.strip(" '\"`")]
            d = d[: m.start()] + d[m.end():]
            break
    for p in DEF:
        m = p.search(d)
        if not m and p.search(resto):
            por_defecto = p.search(resto).group(1).strip()
            break
        if m:
            por_defecto = re.split(r"[,;] (?:i\.e\.|no|keep)|; ", m.group(1).strip())[0].strip(" ,")
            if por_defecto.count(" ") > 2 or por_defecto.startswith("-") and len(por_defecto) > 2:
                por_defecto = None
            d = d[: m.start()] + d[m.end():]
            break
    d = leer.limpia(d).strip(" .;,")
    if len(d) > 110:
        m = re.match(r"^(.{25,}?[a-z0-9)\]'\"])\. +[A-Z(\[\"'`]", d)
        if m:
            d = m.group(1)
    if len(d) > 160:
        corte = max(d.rfind(x, 40, 160) for x in ("; ", ", ", " (", " - "))
        d = d[: corte if corte > 40 else d.rfind(" ", 0, 157)].rstrip(" ,;(-")
    if d[:1].islower() and not re.match(r"^[a-z]+[A-Z0-9_.]", d):
        d = d[0].upper() + d[1:]
    return d, por_defecto, opciones


SOSO = ("None", "[]", "False", "True", "", "none", "false", "nil", "null", "()", "{}", "0s")


def flag(nombres, meta, ayuda, optional=False, tipo=None, choices=None, default=None, nargs=None, grupo=None, repeat=False, required=False):
    en, dd, oo = descripcion(ayuda)
    f = {"names": nombres, "en": en}
    if grupo and not re.match(r"^(optional arguments|options|flags|positional arguments|usage|global flags|arguments|option)$", grupo, re.I):
        f["group"] = leer.limpia(grupo)[:40]
    if required:
        f["required"] = True
    if repeat:
        f["repeat"] = True
    if meta is not None or choices or nargs not in (None, "0") or tipo:
        mm = re.match(r"^\{(.+)\}$", meta or "")
        op = [c for c in choices or [] if c] or oo or (mm and mm.group(1).split(",")) or None
        if meta and not op and "|" in meta and re.match(r"^[\w.-]+(\|[\w.-]+)+$", meta):
            op = meta.split("|")
        v = {"kind": "enum" if op and all(len(o) < 40 for o in op) else adivina(nombres, meta, en, tipo)}
        if v["kind"] == "enum":
            v["choices"] = [{"v": o.strip()} for o in dict.fromkeys(op)]
        if meta and re.match(r"^[\w<>:|/. -]{1,30}$", meta) and meta.lower() not in ("string", "value", "int", "string[]") and v["kind"] != "enum":
            v["name"] = meta
        if meta and meta.endswith("[]") or re.search(r"comma.separated", ayuda or "", re.I):
            v["list"] = ","
        if meta in ("strings", "string[]", "stringArray", "stringSlice"):
            f["repeat"] = True
        if optional or nargs == "?":
            v["optional"] = True
        if nargs in ("+", "*") or (nargs or "").isdigit() and int(nargs) > 1:
            v["nargs"] = nargs if nargs in "+*" else int(nargs)
        dd = default if default not in (None,) else dd
        if dd not in (None,) + SOSO and len(dd) < 60:
            v["default"] = dd
        f["value"] = v
    return f


INTERRUPTOR = {"StoreTrueAction", "StoreFalseAction", "StoreConstAction", "CountAction", "HelpAction", "VersionAction", "BooleanOptionalAction", "AppendConstAction", "store_true", "store_false", "count", "help", "version", "store_const", "append_const"}


def de_parser(p):
    """argparse, optparse or click, as the hook wrote it."""
    r = {"flags": [], "args": [], "commands": []}
    for a in p["actions"]:
        if a["hidden"]:
            continue
        conmuta = a["action"] in INTERRUPTOR or a["nargs"] == "0" or a["action"] == "callback" and a["nargs"] in (None, "0")
        if a["names"]:
            f = flag(a["names"], None if conmuta else a["metavar"] or a["dest"] or "", a["help"], tipo=None if conmuta else a["type"] if a["type"] in VACIOS or a["type"] in ("float",) else None,
                     choices=None if conmuta else a["choices"], default=None if conmuta else a["default"], nargs="0" if conmuta else a["nargs"], grupo=a["group"],
                     repeat=a["action"] in ("CountAction", "count", "AppendAction", "append", "ExtendAction"), required=a["required"])
            r["flags"].append(f)
            if a.get("off"):
                r["flags"].append(flag(a["off"], None, "No: " + (a["help"] or "")))
        else:
            f = flag([a["dest"] or "arg"], a["metavar"] or a["dest"] or "", a["help"], choices=a["choices"], nargs=a["nargs"], tipo=a["type"] if a["type"] in VACIOS else None)
            v = f["value"]
            arg = {"name": leer.limpia(a["metavar"] or a["dest"] or "arg")[:40], "kind": v["kind"], "en": f["en"]}
            for k in ("choices", "list"):
                if k in v:
                    arg[k] = v[k]
            if a["nargs"] in ("?", "*"):
                arg["optional"] = True
            if a["nargs"] in ("+", "*", "-1"):
                arg["repeat"] = True
            r["args"].append(arg)
    for x in p["excludes"]:
        for f in r["flags"]:
            if f["names"][0] in x and len(x) > 1:
                f["excludes"] = [o for o in x if o not in f["names"]]
    for c in p["commands"]:
        d = {"name": c["name"], "aliases": c["aliases"], "en": descripcion(c["help"] or "")[0]}
        d.update({k: v for k, v in de_parser(c.get("parser") or {"actions": [], "excludes": [], "commands": []}).items() if v})
        r["commands"].append(d)
    return r


def de_texto(t, subs, dudas, ruta=""):
    fs, du = leer.lee(t)
    dudas += [(ruta, x) for x in du]
    r = {"flags": [flag(f["names"], f["metavar"], f["help"], optional=f["optional"], grupo=f["group"]) for f in fs], "commands": []}
    for n, al, ayuda in leer.subcomandos(t):
        s = (subs or {}).get(n)
        if s is None and not ayuda:
            continue
        d = {"name": n, "aliases": al, "en": descripcion(ayuda)[0]}
        if s:
            d.update({k: v for k, v in de_texto(s["text"], s.get("subs"), dudas, ruta + " " + n).items() if v})
        r["commands"].append(d)
    return r


def sintaxis(d):
    if d.get("parser"):
        return d["parser"]["lib"]
    t = d.get("text", "")
    if re.search(r'Use ".*\[command\] --help"|^Flags:\n  -', t, re.M):
        return "cobra"
    if re.search(r"\[possible values:|-h, --help\s+Print (this )?help", t):
        return "clap"
    solas = len(re.findall(r"^\s+-[a-zA-Z][\w-]+", t, re.M))
    dobles = len(re.findall(r"^\s+(?:-\w, )?--[a-zA-Z]", t, re.M))
    return "goflag" if solas > dobles * 2 and re.search(r"^\s+-\S+ (string|int|value|duration)", t, re.M) else "getopt"


def global_de_cobra(b):
    """In cobra the flags of the root that show up in the children are global: say it once, in the root."""
    raiz = {f["names"][-1]: f for f in b["flags"]}
    for c in b.get("commands", []):
        quedan = []
        for f in c.get("flags", []):
            if f.get("group", "").lower().startswith("global") or f["names"][-1] in raiz and f["en"] == raiz[f["names"][-1]]["en"]:
                if f["names"][-1] in raiz:
                    raiz[f["names"][-1]]["global"] = True
                    continue
            quedan.append(f)
        c["flags"] = quedan


def borrador(d):
    dudas = []
    b = de_parser(d["parser"]) if d.get("parser") else de_texto(d.get("text", ""), d.get("subs"), dudas)
    sx = sintaxis(d)
    if sx in ("cobra", "clap", "goflag", "getopt"):
        global_de_cobra(b)
    s = {"schema": 1, "name": d["tool"], "aliases": [], "category": "misc", "en": leer.limpia(d.get("summary")), "home": d.get("home") or None, "syntax": sx, "complete": True}
    s.update({k: v for k, v in b.items() if v})
    s["source"] = {"version": re.sub(r"^\d+:|[-+][^-+]*$", "", d.get("version", "")) or None, "from": ["parser" if d.get("parser") else "help"], "package": d.get("package")}
    s["source"] = {k: v for k, v in s["source"].items() if v}
    s["status"] = "generated"
    return s, dudas

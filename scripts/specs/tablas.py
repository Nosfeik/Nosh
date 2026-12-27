#!/usr/bin/env python3
"""Tables of values that many flags share, from what the tools print.

  tablas.py hashcat HASHINFO.json     from `hashcat --hash-info --machine-readable`  -> datos/hashcat-modos.json
  tablas.py john DETALLES.txt         from `john --list=format-details`              -> datos/john-formatos.json
  tablas.py nse script.db             from /usr/share/nmap/scripts/script.db         -> datos/nmap-scripts.json
  tablas.py tampers LISTA.txt         from `sqlmap --list-tampers`                   -> datos/sqlmap-tampers.json
  tablas.py nxc MODULOS.txt           from `nxc <protocol> -L`, one after the other  -> datos/nxc-modulos.json
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.dont_write_bytecode = True
import comun  # noqa: E402

# What people call a mode when they do not remember its name. Written by hand.
APODOS = {
    "0": "md5", "100": "sha1", "1400": "sha256", "1700": "sha512", "1000": "nt nthash sam ntds secretsdump windows", "3000": "lanman sam", "1100": "mscash dcc cached domain", "2100": "mscash2 dcc2 cached domain windows",
    "5500": "netntlmv1 responder", "5600": "netntlmv2 responder smb relay", "27000": "netntlmv1 nt", "27100": "netntlmv2 nt", "13100": "kerberoast kerberoasting tgs rc4 spn", "19600": "kerberoast tgs aes128", "19700": "kerberoast tgs aes256",
    "18200": "asreproast as-rep roast getnpusers", "19800": "kerberos preauth aes128 as-req", "19900": "kerberos preauth aes256 as-req", "7500": "kerberos preauth as-req pa-enc-timestamp", "22000": "wifi wpa wpa2 handshake pmkid hcxpcapngtool", "22001": "wifi wpa pmk", "2500": "wifi wpa hccapx", "16800": "wifi pmkid",
    "500": "$1$ shadow linux cisco", "1800": "$6$ shadow linux", "7400": "$5$ shadow linux", "3200": "$2a$ $2b$ $2y$ blowfish laravel php", "1500": "des unix crypt", "400": "wordpress phpbb joomla $P$ $H$", "7900": "drupal", "10000": "django pbkdf2 sha256", "124": "django sha1", "1600": "apache htpasswd apr1", "300": "mysql41 mysql5", "200": "mysql323", "7401": "mysql8 caching_sha2", "1731": "mssql 2012 2014", "132": "mssql 2005", "131": "mssql 2000", "12": "postgres", "11100": "postgres cram", "28600": "postgres scram", "112": "oracle 11g", "12300": "oracle 12c", "3100": "oracle 7 10g",
    "16500": "json web token hs256 hs384 hs512", "13400": "keepass kdbx", "34300": "keepass 4 kdbx4 argon2", "13000": "rar5", "12500": "rar3", "11600": "7zip 7z", "17200": "zip pkzip", "17210": "zip pkzip", "17220": "zip pkzip", "17225": "zip pkzip", "13600": "zip winzip aes", "9400": "office docx xlsx 2007", "9500": "office docx xlsx 2010", "9600": "office docx xlsx 2013", "10400": "pdf acrobat", "10500": "pdf acrobat", "10700": "pdf acrobat", "22100": "bitlocker", "22911": "ssh id_rsa private key", "22921": "ssh id_rsa private key", "22931": "ssh id_rsa private key", "22941": "ssh id_rsa private key", "22951": "ssh id_rsa private key",
    "11300": "bitcoin litecoin wallet.dat", "15700": "ethereum wallet scrypt", "26600": "metamask wallet", "7300": "ipmi rakp", "5300": "vpn ike psk", "5400": "vpn ike psk", "16100": "tacacs", "4800": "chap iscsi", "8300": "nsec3 dns", "25000": "snmpv3", "25100": "snmpv3", "25200": "snmpv3", "5700": "cisco type 4", "9200": "cisco type 8", "9300": "cisco type 9", "2400": "cisco pix", "2410": "cisco asa", "7000": "fortinet fortigate", "26300": "fortinet fortigate", "15300": "dpapi masterkey", "15900": "dpapi masterkey", "15310": "dpapi masterkey", "15910": "dpapi masterkey", "14600": "luks", "29511": "luks", "16700": "filevault apfs macos", "18300": "apfs macos", "18900": "android backup adb", "8800": "android fde", "12900": "android fde samsung", "5800": "android pin", "13711": "veracrypt", "6211": "truecrypt", "1711": "ldap ssha512", "111": "ldap ssha", "101": "ldap sha", "1722": "macos 10.7", "7100": "macos 10.8", "12700": "blockchain wallet", "14800": "itunes backup ios", "14700": "itunes backup ios", "16600": "electrum wallet", "900": "md4", "6000": "ripemd160", "17400": "sha3-256", "1300": "sha224", "10800": "sha384", "10900": "pbkdf2 sha256", "12000": "pbkdf2 sha1", "12100": "pbkdf2 sha512", "24410": "pkcs8 private key", "24420": "pkcs8 private key", "17010": "gpg pgp private key", "28800": "kerberos db", "31500": "mscash nt", "31600": "mscash2 nt", "35300": "kerberoast tgs nt", "35400": "asreproast nt", "14000": "des kpa", "33700": "microsoft online account", "10": "salted", "20": "salted", "1410": "salted", "1420": "salted", "8900": "scrypt", "34000": "argon2", "18400": "openoffice odf", "20200": "passlib python", "29700": "keepass keyfile", "11500": "crc", "6800": "lastpass", "31800": "1password", "8200": "1password", "23400": "bitwarden", "25500": "stargazer", "27800": "murmurhash3",
}


def escribe(nombre, cab, filas):
    with open(os.path.join(comun.SPECS, "datos", nombre + ".json"), "w", encoding="utf-8") as f:
        f.write("{\n" + "".join("%s: %s,\n" % (json.dumps(k), json.dumps(v, ensure_ascii=False)) for k, v in dict({"schema": 1, "table": nombre}, **cab).items()) + '"values": [\n' + ",\n".join(json.dumps(x, ensure_ascii=False, separators=(",", ":")) for x in filas) + "\n]\n}\n")
    print(nombre, len(filas))


def hashcat(r):
    t = open(r, encoding="utf-8").read()
    version = re.search(r"\(v([\d.]+)\)", t)
    d = json.loads(t[t.index("{"):])
    filas = []
    for v, m in sorted(d.items(), key=lambda x: int(x[0])):
        x = {"v": v, "en": m["name"], "cat": m["category"]}
        if v in APODOS:
            x["words"] = APODOS[v]
        # the fixed beginning of the hash, to offer the mode from the file that is being cracked
        s = re.match(r"^(\{[\w-]+\}|\$[A-Za-z][\w-]*[$*](?:\d{1,2}[$*])?|\$[0-9][a-z0-9]?\$|WPA\*\d\d\*|eyJ|grub\.pbkdf2\.\w+\.|SCRYPT:|0x0[12]00)", m["example_hash"] if isinstance(m["example_hash"], str) else "")
        if s:
            x["sig"] = s.group(1)
        if m["slow_hash"]:
            x["slow"] = True
        if m["is_deprecated"]:
            x["deprecated"] = True
        filas.append(x)
    escribe("hashcat-modos", {"en": "hashcat hash modes (-m)", "es": "Modos de hash de hashcat (-m)", "source": "hashcat %s --hash-info --machine-readable" % (version.group(1) if version else "?"), "license": "MIT"}, filas)


def john(r):
    filas = []
    for l in open(r, encoding="utf-8", errors="replace"):
        c = l.rstrip("\n").split("\t")
        if len(c) < 8 or c[0].startswith("dynamic_"):
            continue
        filas.append({"v": c[0], "en": " ".join(x for x in (c[7], c[8] if len(c) > 8 and c[8].startswith("(") else "") if x)})
    escribe("john-formatos", {"en": "John the Ripper formats (--format)", "es": "Formatos de John the Ripper (--format)", "source": "john 1.9.0-jumbo-1 --list=format-details", "license": "GPL-2.0"}, filas)


def nse(r):
    filas = []
    for l in open(r, encoding="utf-8"):
        m = re.match(r'Entry \{ filename = "([^"]+)\.nse", categories = \{(.*)\} \}', l)
        if m:
            filas.append({"v": m.group(1), "tags": re.findall(r'"([^"]+)"', m.group(2))})
    cats = [("auth", "autenticación"), ("broadcast", "descubre por broadcast"), ("brute", "fuerza bruta"), ("default", "los de -sC"), ("discovery", "descubrimiento"), ("dos", "puede tirar el servicio"), ("exploit", "explota"), ("external", "consulta a terceros"), ("fuzzer", "fuzzing"), ("intrusive", "intrusivos"), ("malware", "malware"), ("safe", "seguros"), ("version", "versión"), ("vuln", "vulnerabilidades"), ("all", "todos")]
    escribe("nmap-scripts", {"en": "nmap NSE scripts and categories (names only)", "es": "Scripts y categorías NSE de nmap (solo nombres)", "source": "nmap script.db", "license": "names and categories; no text of nmap is copied"}, [{"v": c, "es": e, "en": "category", "category": True} for c, e in cats] + filas)


def nxc(r):
    filas, proto = {}, None
    for l in open(r, encoding="utf-8"):
        m = re.match(r"^== (\w+)", l)
        if m:
            proto = m.group(1)
            continue
        m = re.match(r"^\[\*\]\s+([\w.-]+)\s{1,}(.*)$", re.sub(r"\x1b\[[0-9;]*m", "", l).strip())
        if m and proto:
            x = filas.setdefault(m.group(1), {"v": m.group(1), "en": m.group(2).strip()[:180], "tags": []})
            if proto not in x["tags"]:
                x["tags"].append(proto)
    escribe("nxc-modulos", {"en": "NetExec modules (-M); tags are the protocols", "es": "Módulos de NetExec (-M); tags son los protocolos", "source": "nxc <protocol> -L", "license": "BSD-2-Clause"}, sorted(filas.values(), key=lambda x: x["v"].lower()))


def tampers(r):
    filas = [{"v": m.group(1), "en": m.group(2).strip()[:180]} for m in re.finditer(r"^\* ([\w]+)\.py - (.*)$", open(r, encoding="utf-8").read(), re.M)]
    escribe("sqlmap-tampers", {"en": "sqlmap tamper scripts (--tamper)", "es": "Scripts tamper de sqlmap (--tamper)", "source": "sqlmap --list-tampers", "license": "GPL-2.0 (the texts are sqlmap's)"}, filas)


if __name__ == "__main__":
    {"tampers": tampers, "hashcat": hashcat, "john": john, "nse": nse, "nxc": nxc}[sys.argv[1]](sys.argv[2])

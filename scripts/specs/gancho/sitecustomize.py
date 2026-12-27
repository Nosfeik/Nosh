"""Hook for Python tools: write the option parser as JSON and exit, before the tool does anything.

Python imports `sitecustomize` by itself when its folder is in PYTHONPATH. `recoger.py` runs
`tool -h` with this folder there and NOSH_VOLCADO pointing at the file to write. The tool builds its
parser, calls parse_args(), and at that point the parser is written down and the process ends.
"""
import json
import os
import sys

DESTINO = os.environ.get("NOSH_VOLCADO")


def texto(v):
    if v is None:
        return None
    try:
        return str(v)
    except Exception:
        return None


def tipo(v):
    return getattr(v, "__name__", None) or (texto(v) if v else None)


def escribe(d):
    with open(DESTINO, "w") as f:
        json.dump(d, f, ensure_ascii=False)
    sys.stdout.flush()
    os._exit(0)


def ayuda(p, a):
    import argparse

    if a.help is None or a.help is argparse.SUPPRESS:
        return a.help and None
    try:
        return p._get_formatter()._expand_help(a)
    except Exception:
        return texto(a.help)


def de_argparse(p, hondo=0):
    import argparse

    grupos = {}
    for g in p._action_groups:
        for a in g._group_actions:
            grupos[id(a)] = g.title
    excluye = []
    for g in p._mutually_exclusive_groups:
        excluye.append([a.option_strings[0] for a in g._group_actions if a.option_strings])
    acciones, subs = [], []
    for a in p._actions:
        if isinstance(a, argparse._SubParsersAction):
            # aliases share the parser object: group them under the first name
            vistos = {}
            desc = {c.dest: c.help for c in a._choices_actions}
            for nombre, sp in a.choices.items():
                if id(sp) in vistos:
                    vistos[id(sp)]["aliases"].append(nombre)
                    continue
                d = {"name": nombre, "aliases": [], "help": texto(desc.get(nombre)) or texto(sp.description)}
                if hondo < 4:
                    d["parser"] = de_argparse(sp, hondo + 1)
                vistos[id(sp)] = d
                subs.append(d)
            continue
        acciones.append(
            {
                "names": list(a.option_strings),
                "dest": a.dest,
                "nargs": texto(a.nargs),
                "action": type(a).__name__.strip("_"),
                "type": tipo(a.type),
                "choices": [texto(c) for c in a.choices] if a.choices is not None else None,
                "metavar": texto(a.metavar) if not isinstance(a.metavar, tuple) else " ".join(a.metavar),
                "default": None if a.default in (None, argparse.SUPPRESS) else texto(a.default),
                "help": ayuda(p, a),
                "hidden": a.help is argparse.SUPPRESS,
                "required": bool(getattr(a, "required", False)),
                "group": grupos.get(id(a)),
            }
        )
    return {
        "lib": "argparse",
        "description": texto(p.description),
        "prefix_chars": p.prefix_chars,
        "abbrev": bool(getattr(p, "allow_abbrev", True)),
        "actions": acciones,
        "excludes": excluye,
        "commands": subs,
    }


def de_optparse(p):
    acciones = []

    def toma(ops, grupo):
        for o in ops:
            acciones.append(
                {
                    "names": o._short_opts + o._long_opts,
                    "dest": o.dest,
                    "nargs": texto(o.nargs) if o.takes_value() else "0",
                    "action": o.action,
                    "type": texto(o.type),
                    "choices": [texto(c) for c in o.choices] if o.choices else None,
                    "metavar": o.metavar,
                    "default": None if o.default in (None, ("NO", "DEFAULT")) else texto(o.default),
                    "help": None if o.help in (None, "SUPPRESSHELP") else texto(o.help),
                    "hidden": o.help == "SUPPRESSHELP",
                    "required": False,
                    "group": grupo,
                }
            )

    toma(p.option_list, None)
    for g in p.option_groups:
        toma(g.option_list, g.title)
    return {"lib": "optparse", "description": texto(p.description), "actions": acciones, "excludes": [], "commands": []}


def de_click(c, ctx=None, hondo=0):
    acciones = []
    for p in c.params:
        opciones = list(getattr(p, "opts", [])) if p.param_type_name == "option" else []
        otras = list(getattr(p, "secondary_opts", []))
        t = p.type
        acciones.append(
            {
                "names": opciones,
                "off": otras,
                "dest": p.name,
                "nargs": "0" if getattr(p, "is_flag", False) or getattr(p, "count", False) else texto(p.nargs),
                "action": "append" if getattr(p, "multiple", False) else "store",
                "type": getattr(t, "name", None),
                "choices": [texto(x) for x in t.choices] if hasattr(t, "choices") else None,
                "metavar": texto(p.metavar),
                "default": None if callable(p.default) else texto(p.default),
                "help": texto(getattr(p, "help", None)),
                "hidden": bool(getattr(p, "hidden", False)),
                "required": bool(p.required),
                "group": None,
            }
        )
    subs = []
    if hasattr(c, "list_commands") and hondo < 4:
        import click

        mio = click.Context(c, info_name=c.name, parent=ctx)
        for n in c.list_commands(mio):
            s = c.get_command(mio, n)
            if s is None or getattr(s, "hidden", False):
                continue
            subs.append(
                {"name": n, "aliases": [], "help": s.get_short_help_str(200), "parser": de_click(s, mio, hondo + 1)}
            )
    return {"lib": "click", "description": texto(c.help), "actions": acciones, "excludes": [], "commands": subs}


if DESTINO:
    try:
        import argparse

        def _pa(self, *a, **k):
            escribe(de_argparse(self))

        argparse.ArgumentParser.parse_known_args = _pa
        argparse.ArgumentParser.parse_args = _pa
        argparse.ArgumentParser.print_help = _pa
    except ImportError:
        pass
    try:
        import optparse

        def _po(self, *a, **k):
            escribe(de_optparse(self))

        optparse.OptionParser.parse_args = _po
        optparse.OptionParser.print_help = _po
    except ImportError:
        pass
    try:
        import click

        def _pc(self, *a, **k):
            escribe(de_click(self))

        for _c in ("BaseCommand", "Command", "Group", "MultiCommand"):
            if hasattr(click.core, _c):
                setattr(getattr(click.core, _c), "main", _pc)
    except Exception:
        pass

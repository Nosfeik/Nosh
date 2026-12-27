# Specs de herramientas

Una spec es lo que nosh sabe de una herramienta: sus flags, qué recibe cada uno, sus subcomandos y sus plantillas. Es puro dato, un JSON por herramienta. Con eso el resaltado sabe si un flag existe y si su valor cuadra, y el completado sabe qué ofrecer.

```
specs/
  tools/<comando>.json   una por herramienta, un flag por línea
  tipos.json             los tipos de valor, lista cerrada
  sintaxis.json          cómo pega cada familia sus flags y valores
  schema.json            JSON Schema de una spec
  datos/*.json           tablas: modos de hashcat, formatos de john, scripts de nmap, tampers de sqlmap, wordlists, valores por tipo
  indice.json            nombre, alias, categoría y conteos de todas (generado)
  COBERTURA.md           la misma tabla para leerla (generado)
scripts/specs/           de la ayuda de una herramienta a su spec, y las revisiones
```

## Una spec

```json
{
"schema":1,
"name":"ffuf",
"aliases":[],
"category":"web",
"en":"Fast web fuzzer",
"es":"Fuzzer web rápido",
"syntax":"goflag",
"complete":true,
"flags":[
  {"names":["-u"],"value":{"kind":"url"},"required":true,"en":"Target URL","es":"URL objetivo"},
  {"names":["-w"],"value":{"kind":"wordlist","purpose":"dirs","suffix":":KEYWORD"},"repeat":true,"en":"Wordlist","es":"Wordlist"}
],
"templates":[
  {"id":"ffuf-dirs","tags":["web","dirs"],"es":"Directorios","en":"Directories","cmd":"ffuf -u {url}/FUZZ -w {wordlist:dirs}"}
],
"source":{"version":"2.1.0","from":["help"],"license":"MIT","date":"2026-12-26"},
"status":"reviewed"
}
```

**La herramienta.** `name` es el comando como se escribe y también el nombre del archivo; `aliases`, los otros nombres con que aparece (Kali le dice `httpx-toolkit` a `httpx`, e `impacket-secretsdump` a `secretsdump.py`). `complete: false` quiere decir que puede haber flags que no están aquí: uno desconocido no se pinta como error.

**`syntax`** dice cómo se juntan flags y valores, y apunta a `sintaxis.json`: si vale `--flag=valor`, `-fvalor`, `-abc`, una o dos rayas (los `flag` de Go), prefijos únicos (`--pass` por `--password` en argparse) y si los flags pueden ir después de los posicionales.

**Un flag:**

| campo | qué dice |
|---|---|
| `names` | todas sus formas, con sus rayas, la más usada primero |
| `value` | qué recibe; si no está, es un interruptor |
| `repeat` | se puede poner varias veces |
| `required`, `excludes`, `requires` | obligatorio, con cuáles choca y cuáles necesita |
| `global` | también vale después de un subcomando |
| `deprecated` | sigue vivo, pero ya no se ofrece primero |
| `group` | la sección de la ayuda |
| `en`, `es` | una línea; si falta `es`, se usa `en` |

**Un valor:** `kind` es uno de `tipos.json`. Lo demás es opcional: `purpose` (para qué es la wordlist, llave de `datos/wordlists.json`), `optional` (el flag también vale sin valor), `list` (separador si caben varios), `nargs` (toma varias palabras: un número, `+` o `*`), `or` (otros tipos que también valen, como usuario o archivo de usuarios), `at_file` (acepta `@archivo`), `suffix` (lo que puede ir pegado después), `min`, `max`, `default`, `name` (la palabra que usa la ayuda), `choices` o `table` para los `enum`.

`sep` cambia la forma de pegar el valor solo en ese flag: `"="` nada más `--flag=valor`, `"glued"` nada más pegado (`-T4`), `"space"` nada más separado.

**Subcomandos:** `commands` se anida lo que haga falta, y cada uno trae sus `flags`, `args` y `commands`. Los flags que comparten varios van una vez en `sets` y cada subcomando los pide en `use`.

**Posicionales:** `args`, en orden, con los mismos campos que un valor más `name`, `optional` y `repeat`. El tipo `command_line` quiere decir que de ahí al final es otro comando (`proxychains4 nmap ...`, `adb shell ...`): lo que sigue se resalta como línea aparte y no se valida contra esta spec, salvo que sea uno de los subcomandos listados.

## Tipos

Están en `tipos.json`, con cuatro pistas para quien los usa: `secret` (se atenúa y se tapa en el historial y en la bitácora), `path` (`read` debe existir, `write`, `dir`, `write_dir`), `var` (la variable de sesión que lo llena, como `TARGET` o `LHOST`) y `group`. Si el flag no trae opciones propias, `datos/valores.json` tiene sugerencias para algunos tipos: puertos con su servicio, headers, códigos HTTP, filtros LDAP, máscaras.

Agregar un tipo es cambiar `tipos.json` y `schema.json`, y avisar a quien los lee en Rust: la lista es cerrada a propósito.

## Tablas

Un `enum` con `table` saca sus opciones de `datos/<table>.json`, en `values`: `v` es lo que se escribe y `en`/`es` lo que se muestra. Lo que no está en la tabla no es un error, porque cambia con la versión.

`hashcat-modos` trae además `cat`, `words` (cómo le dice la gente: `kerberoast`, `ntds`, `shadow`), `sig` (con qué empieza el hash, para proponer el modo a partir del archivo) y `only`, porque hashcat 8 cambió números: Django PBKDF2 es 10000 en la 7 y 40022 en la 8.

`wordlists` va por propósito. Cada raíz (`roots`) trae los directorios donde puede estar, en orden, y vale el primero que exista: `/usr/share/seclists` en Kali y Arch, `/opt/lists/seclists` en Exegol. `was` es el nombre del archivo en un SecLists viejo y `packed` avisa que hay que descomprimirlo.

## Plantillas

`cmd` es la línea completa con huecos:

| hueco | |
|---|---|
| `{url}` | un valor de ese tipo |
| `{wordlist:dirs}` | con propósito |
| `{port#burp}` | con nombre, para distinguir dos del mismo tipo |
| `{outfile=ffuf.json}` | con valor de fábrica |
| `{{` `}}` | una llave de verdad |

El mismo hueco escrito igual dos veces es el mismo valor. Los de un tipo con `var` se llenan solos si esa variable existe. Los `id` son únicos entre todas las herramientas.

## Agregar o actualizar una herramienta

```sh
scripts/specs/contenedor.sh instala ffuf                 # Kali desechable, solo para leer la ayuda
echo ffuf | scripts/specs/contenedor.sh recoge /tmp/ayudas   # sin red: --help, -h y la de cada subcomando
scripts/specs/specs.py nueva /tmp/ayudas/ffuf.json       # borrador; si ya existe, conserva lo revisado y dice qué cambió
scripts/specs/specs.py ver ffuf                          # un flag por línea
scripts/specs/specs.py hoja ffuf ffuf.txt                # hoja de revisión: tipo y texto de cada flag
scripts/specs/specs.py check ffuf --ayuda /tmp/ayudas    # esquema, coherencia y contra su propia ayuda
scripts/specs/specs.py indice
scripts/specs/contenedor.sh quita
```

A las herramientas en Python no se les parsea el texto: `gancho/sitecustomize.py` deja que armen su parser (argparse, optparse o click), lo escribe y termina el proceso antes de que hagan algo. Si no hay paquete en Kali, `fuente.py` saca los flags del código (Python, Go, Ruby y Rust) sin ejecutarlo.

La hoja de revisión lleva una línea por flag, y el formato completo está al principio de `hoja.py`:

```
-u     url!            URL objetivo
-w     wordlist:dirs*  Wordlist, con palabra clave opcional || Wordlist path and keyword
-mc    status,         Códigos que se muestran
-of    {json;csv;all}  Formato de salida
-s     -               Sin adornos
```

`status` es `reviewed` si alguien comparó cada flag con la ayuda, le puso tipo y texto en los dos idiomas; `partial` si falta alguno; `generated` si solo pasó por el pipeline.

## Licencias

Los textos en inglés vienen de la ayuda de cada herramienta, recortados o reescritos; los de español son de nosh. `source.license` es la licencia de la herramienta y `source.from` de dónde salió: `help`, `parser`, `source`, `docs`, `man` o `completion`. De Exegol solo se usó la lista de nombres y dónde instala sus wordlists.

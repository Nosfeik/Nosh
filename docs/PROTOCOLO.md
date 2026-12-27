# El protocolo entre zsh y el demonio

Lo que se dicen el plugin de zsh y el demonio de nosh, para quien quiera agregar algo o hablarle desde otro lado.

Es un socket Unix por usuario. zsh lo habla con sus propios módulos (`zsh/net/socket`, `zsh/system`) y nunca espera la respuesta mientras se escribe: llega por `zle -F`.

- En Rust: `crates/nosh-core/src/frame.rs` (tramas), `crates/nosh-daemon/src/server.rs` (las peticiones de aquí abajo), `crates/nosh-core/src/service.rs` (cómo agregar otras).
- En zsh: `_nosh_send`, `_nosh_read`, `_nosh_frames` y `_nosh_call` en `zsh/nosh.plugin.zsh`.

## Dónde está el socket

`<carpeta>/nosh.sock`, y la carpeta es la primera que se pueda:

1. `$NOSH_RUNTIME_DIR`
2. `$XDG_RUNTIME_DIR/nosh`, si `$XDG_RUNTIME_DIR` es de este usuario (después de un `sudo -E` no lo es)
3. `/tmp/nosh-<uid>`, como en los contenedores

La carpeta tiene que ser nuestra, 0700 y no un enlace. El demonio solo atiende a su mismo usuario y a root (`SO_PEERCRED`). `nosh.lock` a un lado hace que solo haya uno.

La regla está escrita dos veces, en `runtime::dir` y en `_nosh_find_dir`: si cambia una, cambia la otra.

## La trama

Un renglón ASCII y luego los campos pegados, sin escapar nada:

```
<tipo> <id> <largo1> <largo2> ...\n<campo1><campo2>...
```

- `tipo`: `[a-z0-9-]`, hasta 32 letras.
- `id`: lo pone quien pregunta, y la respuesta trae el mismo. Lo que el demonio manda por su cuenta trae `0`.
- Los largos van en bytes (por eso zsh trabaja con `no_multibyte` al leer y escribir).
- Topes: 4 KiB de encabezado, 512 campos, 4 MiB de cuerpo. Si algo no es una trama, el demonio contesta `error 0` y cuelga.

`highlight 3 2 1\nabc` es la petición 3, con los campos `ab` y `c`.

Una respuesta puede llegar más de una vez con el mismo `id`: la segunda es mejor que la primera (por ejemplo, cuando contesta un disco de red). Quien pregunta decide si todavía le sirve.

Las listas van unidas con NUL. Las parejas también: `nombre\0valor\0nombre\0valor`.

## Peticiones

| Tipo | Campos | Respuesta |
|---|---|---|
| `hello` | versión del plugin, protocolo, y luego parejas de contexto | versión del demonio, protocolo, `ok` o `foreign`; enseguida un `settings` |
| `context` | clave, valor, clave, valor... | ninguna (un `settings` si cambió `variables` o `background`) |
| `var` | de tres en tres: nombre, estado, valor | ninguna |
| `highlight` | cursor, renglón, renglones anteriores (`PREBUFFER`) | regiones, variables que quiere conocer |
| `config` | `get` o `reload` | ruta del archivo, generación, problemas (uno por renglón) |
| `status` | | parejas: `version`, `build`, `pid`, `uptime`, `shells`, `requests`, `memory` (KiB), `config-problems` |
| `bye` | | ninguna; cierra la conexión |
| `quit` | | `quit`, y el demonio termina |
| `pick` | | las teclas de los selectores, en parejas: qué abre y su tecla como la quiere `bindkey`; luego `fzf` (`1`: las tres de fzf se quedan con fzf) y `chosen` (las que escogió el usuario) |
| `pick-at` | cursor, renglón, renglones anteriores | qué lista va ahí (`wordlists`, `files`, `dirs`, `targets` o nada), para qué (`dirs`, `passwords`...), inicio y fin de lo que se reemplaza, lo que dice ahora, y `1` si hace falta un espacio antes |
| `pick-ran` | renglón que corrió | ninguna. El demonio guarda un número (hash) por renglón y su carpeta, en memoria |
| `pick-folders` | | parejas: ese número en hexadecimal y la carpeta |
| `pick-visit` | carpeta | ninguna. La anota en `~/.local/state/nosh/folders` |
| `complete` | idioma, comilla abierta, palabra hasta el cursor, palabras de antes (la orden primero), palabras de después, variables | cuánto se queda de la palabra, y los grupos |
| `template` | `find`, palabras, idioma | ids, textos y líneas |
| `template` | `fill`, id, variables | la línea, y un hueco por renglón: `inicio fin lleno valor nombre` |
| `specs` | | las órdenes que completa, colores de las listas (nombre, texto, elegido), estilo de un hueco, las órdenes que corren a otra, y el color de una carpeta |
| `engage` | `hello` (avísame desde ahora) o `refresh` (los archivos acaban de cambiar) | parejas con lo que está puesto, ver abajo |
| `history` | renglón, y luego los secretos que esta shell ya tiene en una variable | `ok`, `drop`, o `mark` y sus pedazos, ver abajo |
| `log-start` | engagement, inicio (`$EPOCHREALTIME`), shell (`pts/3.4121`), carpeta, target, renglón | ninguna |
| `log-end` | lo mismo, y al final cuánto tardó en segundos y su código (vacío si no se supo) | ninguna |
| `prompt` | `new` o `again`, y lo que la shell sabe, ver abajo | todo lo necesario hasta el Enter, ver abajo |
| `tools` | home, carpeta de configuración, de caché, ruta de `lsd`, ruta de `bat`, archivo de ajustes de `bat` | parejas: `ls-colors`, `lsd` y `bat` (sus carpetas, vacío si va como estaba), `bat-when`, `bat-options`, `millions`, `aliases`. Puede llegar dos veces: la segunda, ya con los temas de `bat` |

Cualquier otra cosa recibe `error` con el mismo `id`: la razón y el tipo que se pidió.

### `hello`

- **`foreign`**: el demonio ve otros archivos que esta shell (un contenedor que comparte la carpeta del host). El plugin se va a `/tmp/nosh-<uid>` y levanta el suyo.
- **Otra versión**: el plugin corre `nosh up` una sola vez. `nosh up` reemplaza al demonio si no es exactamente el binario instalado (versión, fecha y tamaño), así que una shell vieja no tumba a un demonio nuevo.
- **Otro protocolo**: nosh se apaga en esa shell. El número (`PROTOCOL` en `nosh-core`) solo sube si un plugin viejo ya no puede hablar con un demonio nuevo. Agregar peticiones no lo sube.

### `context`

Todo va en el `hello`; después, antes de cada prompt, solo lo que cambió.

| Clave | Qué es |
|---|---|
| `cwd`, `home`, `path` | `path` con `:` |
| `aliases`, `named-dirs` | parejas |
| `galiases`, `saliases`, `functions`, `builtins`, `options` | listas. De las funciones no van las que empiezan con `_`; de las opciones, las de `_nosh_options` |
| `multibyte` | `1`: las posiciones se cuentan en caracteres. `0`: en bytes (locale C) |
| `depth` | colores: `24`, `256`, `16`, `8`, `0` |
| `background` | lo que contestó la terminal (`rgb:1616/1818/1d1d`), o `$COLORFGBG` |
| `variables` | parejas con las `NOSH_*` que ganan al archivo: `accent`, `pieces`, `styles.ip` |

Una clave que nadie conoce se guarda en `Shell::extra`. Para mandar algo nuevo: una función en `_nosh_context_functions` que ponga `now[clave]=valor`.

### `var`

El demonio no recibe las variables de la shell: pide las que aparecen en el renglón, y zsh contesta con su estado.

| Estado | Quiere decir |
|---|---|
| `0` | no existe |
| `1` | existe, y no se dice cuánto vale |
| `=` | existe, y el valor va en el tercer campo |

El valor solo se manda si es una ruta (`/...` o `~...`) o una de la sesión (`TARGET`, `LHOST`, `DOMAIN`...). Una contraseña nunca sale de zsh.

### `prompt`

Campos, en este orden: `new` (después de una orden: se vuelve a revisar git) o `again` (el mismo, otra vez), carpeta, columnas, celdas libres a la derecha (`ZLE_RPROMPT_INDENT`), `1` si la fuente tiene dibujos, código de salida (`0` si no corrió nada), milisegundos que tardó, trabajos atrás, `1` si es root, `usuario@host` si es por SSH, target, nombre del engagement y su carpeta. Después, `es` o `en`, la orden del renglón que alguna pieza espera, `1` si corrió algo, y `NOMBRE=valor` de cada variable que las piezas pidieron. Por ahí mismo van otras cosas que no son variables: `pipestatus=1 0` si la última orden fue un tubo, `packed=1` si la shell sabe leer el lado derecho en un solo campo, y `wants=` con la firma de la lista de variables que ya tiene.

`_nosh_p_ask` (`zsh/lib/draw.zsh`) arma la petición y `Ask::read` (`crates/nosh-prompt/src/service.rs`) la lee. Para mandar algo más no hace falta otro campo: va al final como `nombre=valor` y aparece en `Ask::vars`.

Respuesta:

| Campo | Qué es |
|---|---|
| 0 | lo que va antes de la orden, como prompt de zsh |
| 1 | la columna donde empieza la orden |
| 2 | a qué se encoge con Enter; vacío si se queda como está |
| 3 | el renglón de abajo (solo `below`), o nada |
| 4 | `1` si lleva un renglón vacío antes |
| 5 | el color del cursor, o nada |
| 6 | lo que zsh dibuja cuando nadie contesta, en seis renglones: la marca si salió bien y si falló, la carpeta, `❯` en los dos casos, y el código con `@` en su lugar. zsh lo guarda en `~/.cache/nosh/prompt` para el primer prompt de la siguiente terminal |
| 7 | las variables cuyo valor tiene que venir en la siguiente petición. Con `packed=1`, `=firma NOMBRE NOMBRE...`, o nada más `=` si la shell ya tiene esa lista |
| 8 | las órdenes que alguna pieza espera, con `\|` entre ellas |
| 9 en adelante | el lado derecho, en parejas: ancho y texto, de completo a lo menos que queda. Con `packed=1`, todas en el 9, unidas con NUL. Las que no caben ni con el renglón vacío no se mandan |

- **Con el mismo `id` puede llegar otra vez**, mejor: terminó git, subió o se cayó la VPN. Solo si algo de lo visible cambió. zsh lo redibuja, o lo deja para la siguiente tecla si hay una lista de completado o una búsqueda abierta.
- A una shell que no manda los campos después de la carpeta del engagement se le contesta sin 7 ni 8: es de antes de que los hubiera.
- Lo que llega tarde no mueve lo que ya está escrito: si cambia el ancho de la izquierda, espera a que el renglón esté vacío.
- Lo que averiguan las piezas lentas llega en montón: el demonio junta lo que salga en 2 ms y manda el prompt una sola vez. Al cambiar de carpeta, una pieza lenta sigue diciendo lo de antes 100 ms como máximo.
- `zsh/nosh.instant.zsh` abre su propia conexión, pregunta una vez y cuelga. Lo que no puede saber antes del `.zshrc` (fondo de la terminal, `NOSH_*`, `PATH`) se lo deja la shell anterior en `~/.cache/nosh/start`.
- zsh lo espera **5 ms como máximo**. Después dibuja lo que sabe y cambia al bueno cuando llega.
- Lo que viene para enseñarse no se puede ejecutar, con `prompt_subst` o sin él: `$` va como `$%{%}`, la barra como `\%{%}`, el acento grave como `'`, y lo invisible como `?`. Los nombres de carpetas y ramas los escribe cualquiera.
- Quien cambie `$TARGET` con el renglón abierto llama `_nosh_prompt_refresh`.
- **git se lee con la biblioteca `gix`, nunca corriendo `git`**: un `.git` sacado de un target puede traer órdenes en su configuración (`core.fsmonitor`, los filtros), y `git status` las correría.

### `highlight`

- El **cursor** va en las mismas unidades que `$CURSOR`. Más allá del final significa que el renglón ya se terminó: lo que estaba a medias ya cuenta como error.
- **Regiones**: un renglón por región, ya como lo quiere `region_highlight`: `inicio fin estilo memo=nosh`.
- **Variables**: nombres separados por espacio. zsh contesta con `var` y vuelve a preguntar.
- Va **una petición a la vez**. Si el renglón cambió mientras venía la respuesta, esa se tira y se pregunta por el de ahora. Por eso un demonio trabado nunca llena el socket.

### `complete`

- Las **palabras** van como están escritas, con sus comillas: son las de zsh (`words`, `PREFIX`), que ya quitó `sudo` y los alias. La comilla abierta no va en la palabra: zsh la aparta.
- Las **variables** son las de la sesión que tengan valor: nombre y `=valor`. De una contraseña, el nombre y nada.
- La respuesta empieza con cuántos caracteres de la palabra se quedan como están (`9` en `--script=vul`). Sigue `group`, clase, etiqueta de zsh, título y detalle; y si la clase es `matches`, uno o más `set`, opciones de `compadd`, lo que se ve (`nombre:texto`, como lo quiere `_describe`) y lo que se escribe (vacío si es lo mismo).
- Las otras clases las hace zsh: `files` (el detalle es el patrón), `dirs`, `commands`, `line` (de esa palabra en adelante es otra orden) y `message` (no hay qué ofrecer; el título dice qué va ahí).
- `-U` en un `set` quiere decir que no empiezan como lo escrito: el demonio los encontró por su texto.

Mientras zsh completa no se puede pintar: lo que llegue de otra petición se guarda en `_nosh_held` y se atiende al terminar.

### `engage`

`generation`, `engagement`, `dir`, `target`, `shown`, `targets` y `scope` (uno por renglón), `log` (`1` si se está grabando), `tunnel`, `interface`, `lost`, y una `var.NOMBRE` por cada variable que hay que exportar. Lo arma `Current::pairs`.

Lo mismo, unido con NUL, queda en el archivo `engage` junto al socket: es lo que lee una shell que no tiene demonio a quien preguntarle.

### `history`

`mark` trae el número para la primera variable nueva y luego los pedazos del renglón: texto, secreto, texto, secreto, texto. Entre dos textos la shell escribe el nombre de su variable (`NOSH_SECRET_12`): la que ya tenía ese valor, o una nueva. El `$` y las comillas que hagan falta ya vienen en el texto. `nosh redact` hace lo mismo por su entrada y su salida, unido con NUL, para cuando no hay demonio.

### `log-start` y `log-end`

El inicio y la shell identifican la orden. `log-end` lo repite todo, así que si el demonio no estaba cuando empezó, el renglón se escribe completo al final.

## Lo que manda el demonio por su cuenta

| Tipo | Campos | Cuándo |
|---|---|---|
| `settings` | parejas: `generation`, `highlight` (`0` o `1`) | después del `hello`, y cada vez que cambia el archivo de configuración o el tema de nosbar |
| `engage` | las parejas de arriba | cada vez que cambia el engagement, el target, una variable o el túnel, a las shells que dijeron `engage hello` |

Al recibir `settings`, zsh vuelve a pedir los colores del renglón abierto. Así se repintan todas las terminales sin reiniciarlas.

## Cuando algo sale mal

- **Sin binario o sin demonio**: la shell queda como estaba, y `zsh-syntax-highlighting` sigue pintando si está cargado.
- **El demonio se va por falta de uso** (`NOSH_IDLE`, 30 minutos): los colores se quedan. La siguiente tecla levanta otro.
- **Se muere o no contesta en 2 segundos**: cuenta como falla y se vuelve a conectar con `nosh up`. A las tres seguidas, nosh se apaga en esa shell. Una respuesta buena borra la cuenta.
- **Descriptores**: el socket va en uno alto (10 o más), para no estorbarle a `exec 3<>/dev/tcp/...`. zsh no puede marcarlo para que se cierre en los hijos: lo heredan, y por eso existe `bye`.

## Agregar una petición

1. En su crate, un `Service`: `kinds()` dice qué tipos contesta y `call()` regresa `Reply::Fields`. Si puede tardar, `slow()` la manda a su propio hilo; con `Reply::Later` contesta después con `session.send`, y `session.superseded` dice si ya nadie la espera.
2. Una línea en `services()`, en `crates/nosh/src/main.rs`.
3. En zsh, en `zsh/lib/<función>.zsh`: `_nosh_send tipo campos...` y una función `_nosh_on_tipo id campo...`. Solo si no se puede seguir sin la respuesta (completar, por ejemplo): `_nosh_call segundos tipo campos...`, que la deja en `reply`.
4. Su renglón en esta tabla.

## Lo que no pasa por el demonio

El selector (`nosh pick`) y `nosh locate` son procesos aparte: leen el índice de archivos directo del disco (`~/.cache/nosh/files-<máquina>.idx`, mapeado), así que sirven sin demonio y él no lo tiene en memoria. El demonio solo manda ponerlo al día (`nosh locate --refresh --quiet`, en otro proceso y con la prioridad más baja): al llegar la primera shell y, mientras se use, si tiene más de 10 minutos. Al abrir el selector de archivos también se pone al día.

# El prompt por dentro

El prompt son piezas (lo que dice) y una forma (cómo se dibuja). Las piezas las averigua el demonio, y zsh nunca las espera: lo que tarda se dice cuando se sabe.

## Dónde va cada cosa

```toml
layout = "islands"
left = ["machine", "dir", "vpn", "git"]     # en este orden
right = ["result", "target"]
```

Lo que no pongas en ninguna lista sigue en `pieces` y se va al lado que diga la forma. Si la orden tiene su propio renglón, `before` y `beside` son los lados de ese renglón.

Desde la terminal es lo mismo, y las que ya tienes abiertas cambian en el momento:

```bash
nosh config set left machine,dir,vpn,git
nosh config set piece.time.seconds true
nosh config get layout
nosh config unset left
```

## Que salga desde el primer instante

El prompt normal sale cuando termina de cargar tu `.zshrc`. Si quieres que salga desde que se abre la terminal, pon este renglón **al principio** del `.zshrc`. Es aparte del que va al final, y sin él todo sigue igual:

```bash
[[ -r ~/.local/share/nosh/zsh/nosh.instant.zsh ]] && source ~/.local/share/nosh/zsh/nosh.instant.zsh
```

Mientras carga lo demás ya puedes escribir, y lo que escribas se queda en el renglón. Algunas cosas que conviene saber:

- Lo que imprima tu `.zshrc` se guarda y sale arriba del primer prompt.
- Si pregunta algo con `read` o `vared`, el prompt se quita y te lo pregunta como siempre. Las preguntas que hace otro programa van antes del renglón.
- Lo que necesite la terminal para él solo también va antes: una imagen o un `exec tmux`. Si una terminal nunca llega a su prompt, las que siguen abren sin esto hasta que cambies el `.zshrc`.
- Si también tienes el de powerlevel10k, gana el que esté primero, así que pon el de nosh arriba.
- La primera vez no sale, porque nosh todavía no ha dibujado ningún prompt.

## Lo mínimo

Lo que se escribe la primera vez es la carpeta y el símbolo, y de ahí prendes lo que quieras:

```toml
sign = "❯"
icons = "none"
pieces = ["dir"]
left = ["dir"]
right = []
mark = "none"
```

Un archivo que no dice nada sigue siendo lo de fábrica: el fantasma y las seis piezas de siempre.

## La forma

`layout` es una forma con nombre, y sirve para empezar de algo ya armado. Están dibujadas en [DETALLES](DETALLES.md#cómo-se-ve).

| `layout` | |
|---|---|
| `classic` | Un renglón, puro texto. Es la de fábrica, y la que uso |
| `side` | Un renglón, con todo a la derecha |
| `above` | Una banda sobre la orden |
| `below` | En un renglón abajo, que se va con Enter |
| `islands` | Cada pieza en su cápsula |
| `trail` | Puntos de lado a lado, para que se los coma el fantasma |
| `rail` | Una barra a la izquierda, que cambia de color cuando algo falla |
| `whisper` | Con palabras y sin íconos |
| `crypt` | Un marco, y las piezas cuelgan de él |
| `ribbon` | Un color por pieza, con cortes inclinados |
| `mist` | Un renglón, un color por pieza que se difumina |

Cada una de estas claves le cambia una sola cosa, y con `"auto"` regresa a lo que diga la forma. Son las que mueves en la ventana:

| Clave | Valores |
|---|---|
| `rows` | `one`, `above`, `below`: todo en un renglón, o en otro arriba o abajo de la orden |
| `sides` | `split`, `left`, `right` |
| `fill` | `none`, `band`, `soft`, `solid`: lo que va detrás del texto |
| `joint` | `space`, `dot`, `bar`, `slash`, `flat`, `point`, `round`, `slant`, o el texto que quieras: entre dos piezas |
| `ends` | `flat`, `point`, `round`, `slant`, `fade` |
| `frame` | `none`, `left`, `right`, `both`, `rail` (una barra a la izquierda), `rule` (una línea sobre el prompt; con `rows = "below"` no sale) |
| `gap` | `blank`, `dots`, `line`: entre un lado y el otro |
| `sign` | `none`, `arrow`, o el texto que quieras: antes de la orden |
| `icons` | `none`, `few`, `many` |
| `words` | `few`, `many`: `~/app` o `en ~/app` |

Aparte están `mark`, `past` (a qué se encoge al dar Enter), `keep` (`none`, `moved`, `all`: cuáles se quedan completos), `spacing`, `slow`, `charset` (`auto`, `nerd`, `nerd2`, `unicode`, `ascii`) y `colors` (`auto`, `24`, `256`, `16`, `8`, `0`).

### El separador y el símbolo que quieras

`joint` y `sign` también aceptan cualquier texto de una a tres celdas de ancho. Se cuentan celdas y no letras: `漢` ocupa dos.

```bash
nosh config set joint '|'          # ~/app | main
nosh config set joint '::'
nosh config set joint-color accent
nosh config set sign '$'
nosh config set sign-color '#ff8800 bold'
nosh config set sign-root '!'      # sin esto, root lleva #
```

Con `fill = "soft"` o `"solid"` los fondos se tocan y el separador cierra la pieza de la que viene, sobre su color. Si es un nombre como `point` o `slant`, un fondo entra en el otro con esa forma.

El símbolo que escribes se pone del color de error cuando la orden falla, aunque tenga `sign-color`. Los prompts pasados con `past = "arrow"` llevan el mismo. Si tu texto es igual a un nombre gana el nombre: `dot` es el punto, no las tres letras. Lo que no cabe, o que cada terminal dibuja de otro ancho (como un emoji hecho de varios), no se acepta, y `nosh config check` te dice por qué. Donde solo hay ASCII sale lo más parecido: `❯` es `>`.

`joint-color`, `sign-color` y `sign-root` regresan a lo suyo con `"auto"`.

## Una pieza a tu gusto

```toml
[piece.vpn]
side = "left"               # left, right, before, beside
icon = "V"                  # vacío: sin ícono
color = "accent bold"       # un color de la paleta, o "#ff8800"
word = "desde"

[piece.time]
with = ["kubectl", "helm"]  # solo mientras escribes una de estas
inside = ["~/clientes", "Cargo.toml"]  # solo ahí, o donde haya ese archivo
show = "always"             # aunque no tenga nada especial que decir

[piece.target.like]
"10.10.*" = "error bold"    # el color, según lo que diga

[piece.dir.icons]
"~/clientes/*" = "C"        # y el ícono
```

`color` es el del texto, y con `fill = "solid"` el del fondo. Para decir los dos, `color = "bg=#112233 #ff8800"`. Desde la terminal es `nosh config set piece.dir.color '#ff8800'`, y `nosh config unset piece.dir.color` lo quita. En `git` es el de la rama; los cambios se siguen viendo aparte.

`attention` y `wrong` son los colores de cuando algo pide que lo veas y de cuando está mal. En `like` y en `icons` gana el patrón más largo. `nosh config check` te dice si algo no existe.

### Las opciones de cada una

| Pieza | Opciones |
|---|---|
| `result` | `pipe` (el código de cada parte del tubo), `signals` (el nombre de la señal) |
| `machine` | `says`: `both`, `user`, `host` |
| `dir` | `cut`: `auto`, `unique`, `last`, `middle`, `none`. `folders`, cuántas deja con `last`. `start`: `home`, `project`. `anchors`, los proyectos completos. `links`: `plain`, `mark`, `real` |
| `git` | `detail`: `short`, `full`, `words` |
| `vpn` | `fallen`, si avisa cuando se cae |
| `time` | `hours`: `24`, `12`. `half` (am y pm), `seconds`. `date`: `none`, `dd/mm`, `mm/dd`, `yyyy-mm-dd` |
| `took` | `from` (segundos), `decimals`. `format`: `units`, `clock` |
| `vi` | `letter`, solo la letra |
| `direnv` | `blocked`, si dice lo que falta permitir |
| `load` | `minutes`: `1`, `5`, `15`. `from`, `critical` |
| `ram`, `swap`, `disk` | `says`: `percent`, `used`, `free`. `from`, `critical` |
| `battery`, `wifi` | `low`, `critical`. La batería también tiene `left`, el tiempo que queda |
| `ip` | `interface`: un nombre o un patrón, `nord*` |
| `python`, `package` | `name` |
| `kube` | `namespace`, `long` (el nombre completo) |
| `aws`, `gcloud` | `region` y `account` |
| `engagement` | `days` |
| `text`, `text2`, `text3` | Una de las tres: `value`, `file` o `var` |

Las que son un porcentaje dicen desde cuánto sale la pieza (`from`, `low`) y desde cuánto está mal (`critical`). La lista completa de piezas está en [DETALLES](DETALLES.md#las-piezas).

## La paleta

`palette` es de donde salen los colores del prompt, de la línea y de los buscadores. `accent`, `mine` y `error` van encima. Para hacer una tuya basta con los que quieras cambiar:

```toml
palette = "noche"

[palettes.noche]
dark.accent = "#f2b84b"
dark.mine = "#7bd88f"
light.accent = "#8a5a00"
```

Los papeles que más se notan son `accent` (lo del target), `mine` (lo tuyo) y `error`. Los demás son `theirs`, `text`, `soft`, `dim`, `faint`, `box`, `frame`, `command`, `runner`, `option`, `string`, `path`, `var` y `change`. El que no digas se calcula, y `[palettes.nosh]` cambia la de fábrica.

## Agregar una pieza

1. Un renglón en `pieces!`, en `crates/nosh-config/src/section/piece.rs`: `Node node;`.
2. Su archivo, `crates/nosh-prompt/src/piece/node.rs`, con un `KIND`: cómo se llama, su ícono, sus colores, sus opciones y una función que contesta qué decir. `time.rs` es la más corta.
3. Su prueba, en el mismo archivo, y en `samples.rs` dónde dice lo que pusiste en `sample`. Es lo que enseña la ventana, y no puede enseñar algo que el prompt no va a decir.

La función recibe un `Around`: la carpeta, las variables que la pieza pidió en `vars`, sus opciones, y con qué leer un archivo o buscar uno hacia arriba. `cost` dice cuánto cuesta: `Free` y `File` se preguntan en cada prompt; `Slow` se averigua en otro hilo y el prompt se corrige cuando contesta.

Dos reglas: una pieza nunca corre programas (un proyecto ajeno podría traer el suyo) y nunca sale a la red. Y no pidas variables con secretos, porque su valor viaja al demonio.

## Agregar una forma

Un valor en `Layout`, en `crates/nosh-config/src/section/shape.rs`, su renglón en `LAYOUT` y su `Shape`. No lleva código de dibujo: todas salen del mismo, en `crates/nosh-prompt/src/draw/`. Su nombre para la ventana y el asistente va en `LAYOUTS`, en el mismo archivo, y una prueba te avisa si falta.

Para verla en un zsh de verdad, sin abrir ninguna ventana:

```bash
scripts/lab shot foto.png dark 'layout = "islands"' "Con target" "Falló"
```

# nosh a detalle

- [Instalación](#instalación)
- [¿Qué le mueve a mi shell?](#qué-le-mueve-a-mi-shell)
- [Apagarlo o quitarlo](#apagarlo-o-quitarlo)
- [En un contenedor](#en-un-contenedor)
- [Qué hace](#qué-hace)
- [El prompt](#el-prompt)
- [`lsd` y `bat`](#lsd-y-bat)
- [Cómo apagar cada cosa](#cómo-apagar-cada-cosa)
- [Para el día a día](#para-el-día-a-día)
- [Configuración](#configuración)
- [Qué tan rápido es](#qué-tan-rápido-es)
- [Las herramientas que conoce](#las-herramientas-que-conoce)
- [Lo que no hace](#lo-que-no-hace)
- [Cómo está hecho](#cómo-está-hecho)
- [Desarrollo](#desarrollo)

## Instalación

Necesitas Linux x86_64, zsh 5.9 o más nuevo y, para compilar, Rust 1.95 o más nuevo con un compilador de C. El binario sale estático, así que también hace falta la glibc estática: en Arch y en Debian ya viene con `glibc` y `libc6-dev`, y en Fedora es `glibc-static`. En la terminal usa una [Nerd Font](https://www.nerdfonts.com) para los íconos.

La ventana de ajustes corre en Wayland y en X11, y no necesita GTK ni Qt.

`--real` es para que no instales en tu home por accidente: sin eso, el script nada más acepta otra carpeta. Si quieres empezar con el prompt como sale en las fotos, con el logo de tu distro, agrégale la configuración de ejemplo. Solo la copia si todavía no tienes una, y con ella ya no se abre nada la primera vez:

```bash
scripts/install --real --config config/ejemplo-clasico.toml ~
```

## ¿Qué le mueve a mi shell?

- **El prompt.** Toma el lugar de powerlevel10k. Con `NOSH_PROMPT=0` te quedas con el tuyo.
- **Los colores de la línea.** Los pone nosh en lugar de `zsh-syntax-highlighting`. Si el demonio de nosh no contesta, vuelve a pintar el plugin, así que déjalo cargado.
- **`Ctrl+T`, `Ctrl+R` y `Alt+C`.** Abren los buscadores de nosh y no los de fzf. Con `fzf-keys = true` en la configuración regresan a fzf.
- **Tab.** Solo cambia en las herramientas que nosh conoce; en lo demás contesta el completado de zsh.
- **El historial.** Las contraseñas, los tokens y los hashes ya no se guardan.
- **Órdenes nuevas.** `target`, `eng`, `note` y `keep`, si esos nombres están libres.
- **`lsd`, `bat` y `LS_COLORS`.** Salen con la paleta de nosh, nada más en esa terminal. Tus archivos de configuración no se tocan. Con `NOSH_TOOLS=0` todo queda como estaba.
- **Alias.** `ls`, `ll`, `la`, `lt` y `cat`, solo si dices que sí y no tienes uno con ese nombre.

`zsh-autosuggestions` sigue funcionando igual.

La primera vez también hace un índice con los nombres de tus archivos, para buscarlos rápido. Queda en `~/.cache/nosh` y solo tú lo puedes leer. En una máquina con 1.4 millones de archivos pesa 32 MB. Si no lo quieres, `locate-roots = []`.

## Apagarlo o quitarlo

| | |
|---|---|
| `NOSH=0` escrito en una terminal | En el siguiente prompt esa terminal regresa a como estaba. `unset NOSH` lo prende otra vez |
| `NOSH=0` antes del renglón, en el `.zshrc` | nosh no carga nada |
| `scripts/uninstall --real ~` | Quita el programa, la configuración y los índices. Tus engagements se quedan y te dice dónde están; con `--engagements` también los borra |

El renglón del `.zshrc` lo quitas tú, aunque si se queda no hace nada. Si lo pusiste en `~/.zshrc.local`, de ahí sí lo quita el script.

## En un contenedor

El binario es estático y adentro solo necesita zsh, así que sirve el mismo que compilaste. En Kali están corridas las pruebas; Debian y Exegol deberían jalar igual, pero ahí no está probado. Se puede montar:

```bash
docker run -it \
  -v ~/.local/share/nosh/bin:/root/.local/share/nosh/bin:ro \
  -v ~/.local/share/nosh/zsh:/root/.local/share/nosh/zsh:ro \
  kalilinux/kali-rolling
```

O copiarlo a uno que ya tengas:

```bash
docker exec CONTENEDOR mkdir -p /root/.local/share/nosh
docker cp ~/.local/share/nosh/bin CONTENEDOR:/root/.local/share/nosh/
docker cp ~/.local/share/nosh/zsh CONTENEDOR:/root/.local/share/nosh/
```

Adentro va el mismo renglón al final de `/root/.zshrc`. La imagen de Kali no trae zsh, se instala con `apt update && apt install zsh`.

No montes la carpeta `~/.local/share/nosh` completa. Ahí es donde se guardan los engagements: si la montas de solo lectura, `target` no puede guardar, y si la montas con escritura, el root del contenedor te deja en tu home archivos que tu usuario ya no puede leer. Montando solo `bin` y `zsh`, los engagements del contenedor se quedan en el contenedor.

## Qué hace

Todo lo que sale en las fotos es inventado: los hosts, las contraseñas y lo que contestan las herramientas.

### Resaltado

<p align="center">
  <img src="img/resaltado.png" width="100%" alt="Doce líneas de un día normal, resaltadas">
</p>

Distingue lo que importa en un pentest: IPs, rangos, puertos, dominios, URLs, usuarios, hashes, paquetes de Android, headers, payloads, wordlists y dónde va el `FUZZ`. También separa lo tuyo de lo del target, por ejemplo tu `LHOST` y la IP que estás atacando, y reconoce las contraseñas.

Y marca lo que está mal antes de que le des Enter: el comando que no existe, el flag que esa herramienta no tiene, la wordlist que no está donde dices, la comilla que se quedó abierta. También señala un host que no está en el alcance del engagement. En las líneas que van dentro de otra (`bash -c '...'`, `ssh host '...'`, `docker exec`) hace lo mismo.

### Completado

<p align="center">
  <img src="img/completado.png" width="100%" alt="Los flags de gobuster dir, cada uno con su descripción">
</p>

Tab enseña los flags con lo que hace cada uno. Salen primero los obligatorios que te faltan, y los que ya pusiste no se repiten. Después de un flag ofrece lo que va ahí: wordlists si pide una wordlist, tus interfaces con su IP, los hosts de `/etc/hosts`, los targets del engagement o los `.apk` de la carpeta.

<p align="center">
  <img src="img/completado-valores.png" width="100%" alt="Después de -w en ffuf salen las wordlists de directorios">
</p>

Las tablas se buscan por nombre. `hashcat -m kerbe` y Tab te da los modos de Kerberos, y si en la línea ya está el hash o su archivo, te ofrece nada más los modos que le quedan. Igual con los formatos de john, los scripts de nmap y los tampers de sqlmap.

<p align="center">
  <img src="img/completado-tabla.png" width="100%" alt="Los modos de hashcat que tienen que ver con Kerberos">
</p>

### Plantillas

<p align="center">
  <img src="img/plantilla.png" width="100%" alt="La plantilla de servicios de nmap, con el target puesto y el hueco de los puertos a medio llenar">
</p>

Son 172 líneas completas con huecos. Escribes `nmap servicios` y `Ctrl+X Ctrl+T`, o las buscas con `Alt+E`. Lo que ya se sabe, como el target, llega puesto. Con Tab pasas al siguiente hueco, con Shift+Tab regresas, y si te falta uno, Enter no corre la línea: te lleva a él.

### Buscadores

`Alt+I` abre tus wordlists, ya filtradas según el flag donde estás, con cuántas líneas tienen y qué traen. Conoce las de SecLists y le puedes agregar tus carpetas.

<p align="center">
  <img src="img/wordlists.png" width="100%" alt="El buscador de wordlists, ya filtrado a las de directorios">
</p>

<p align="center">
  <img src="img/locate.png" width="49%" alt="Buscar un archivo de toda la máquina">
  <img src="img/historial.png" width="49%" alt="Buscar en el historial">
</p>

`Ctrl+T` busca archivos en toda la máquina y `Ctrl+R` en el historial, con la hora de cada orden y la carpeta donde la corriste, si fue con nosh prendido. Se escribe como en fzf: `raft med`, `'exacto`, `^inicio`, `fin$`, `!sin`. En scripts es `nosh locate`, y a `nosh pick` le puedes mandar cualquier lista por un pipe.

### Engagements

<p align="center">
  <img src="img/dos-terminales.png" width="100%" alt="El target se fija en una terminal y la otra ya lo tiene">
</p>

`target set 10.10.11.42` exporta `$TARGET` en todas las terminales abiertas. Si le das un puerto o una URL, también `$RPORT` y `$URL`. `$LHOST` es la IP de tu lado en el túnel que lleva a ese target.

Con `eng new olmeca --scope 10.10.11.0/24` empiezas un engagement, que junta los targets, el alcance, las variables, las notas y la bitácora.

<p align="center">
  <img src="img/bitacora.png" width="100%" alt="La bitácora: cada orden con su hora, cuánto tardó, el target y cómo terminó">
</p>

La bitácora anota cada orden con su hora, su duración, el target y el código de salida. La orden queda escrita desde que empieza, así que si se apaga la laptop a medio escaneo no la pierdes. `nosh log export -o reporte.md` la saca en Markdown para el reporte, con el alcance, las notas y lo que marcaste como evidencia. Si corres algo con `keep` adelante (`keep nmap -sV $TARGET`), también guarda lo que escribió.

Son archivos de texto en `~/.local/share/nosh/engagements` y se pueden editar a mano.

### Contraseñas fuera del historial

<p align="center">
  <img src="img/secreto.png" width="100%" alt="La contraseña de nxc queda en el historial como $NOSH_SECRET_2, y la línea se puede volver a correr">
</p>

Cuando una línea trae una contraseña, un token o un hash, en el historial y en la bitácora queda `$NOSH_SECRET_2` en su lugar. En esa terminal la variable tiene el valor, entonces puedes traer la línea con la flecha y volver a correrla.

En otra terminal, o al día siguiente, esa variable está vacía. La herramienta corre sin contraseña y no te avisa.

## El prompt

Toma el lugar de powerlevel10k. Son piezas (lo que dice), cómo se dibujan y una paleta (de qué color). Todo se cambia desde la ventana, desde la terminal o en el archivo, y las terminales abiertas cambian en ese momento.

Lo que tarda se averigua aparte: el prompt sale con lo que ya se sabe y se corrige solo cuando llega lo demás. Git lo lee sin correr `git`, porque un `.git` que bajaste de un target puede traer comandos en su configuración.

### Las piezas

De fábrica trae `result`, `machine`, `dir`, `git`, `vpn` y `target`. Las demás las pones tú, y casi todas salen nada más cuando tienen algo que decir; con `show = "always"` se quedan siempre.

<p align="center">
  <img src="img/prompt-pentest.png" width="100%" alt="Las piezas del pentest: el engagement con su fecha, el alcance, la identidad, el ticket, un puerto en espera y proxychains">
</p>

**Pentest**

| Pieza | Qué dice |
|---|---|
| `vpn` | Tu IP en el túnel que lleva al target, `+1` si hay más túneles, y `× tun0` si se cayó |
| `target` | El target |
| `engagement` | Su nombre y cuántos días lleva. Con `eng set UNTIL=2027-01-15`, los que faltan |
| `scope` | Si el target está fuera de alcance, o cuál es de los que tienes (`2/3`) |
| `identity` | Con qué usuario entras: `eng set LOGIN=svc_web DOMAIN=olmeca.htb` |
| `ticket` | De quién es el ticket de `KRB5CCNAME` y cuánto le queda |
| `proxychains` | Por dónde sale, mientras escribes `proxychains` |
| `listener` | Los puertos que dejaste abiertos desde esa terminal |
| `android` | El teléfono que tienes por USB con depuración |

**Shell**

| Pieza | Qué dice |
|---|---|
| `result` | El código o la señal con que terminó lo último, si falló. Con `pipe = true`, el de cada parte del tubo |
| `took` | Cuánto tardó. Sin ella lo dice `result` |
| `machine` | Dónde estás, si no es lo de siempre: contenedor, SSH, root u otro usuario |
| `dir` | La carpeta. `cut` dice cómo se recorta |
| `jobs` | Los trabajos que tienes atrás, y si alguno está detenido |
| `vi` | El modo, si editas la línea con vi |
| `nested` | Si la abriste desde yazi, ranger, nvim, `nix-shell` y otros |
| `direnv` | Lo que cargó direnv, o que hay un `.envrc` sin permitir |
| `history` | Si el historial es el de la carpeta, con `per-directory-history` |
| `text`, `text2`, `text3` | Un texto tuyo, la primera línea de un archivo o una variable. Sin texto no salen |

**Sistema**: `time`, `load`, `ram`, `swap`, `disk`, `battery`, `ip`, `wifi`, `proxy` y `arch`. La carga, la memoria y el disco salen cuando ya van altos, y la batería cuando no estás conectado.

**Git**: `git` y `vcs`, que es para Mercurial y Jujutsu. Con `detail = "full"`, git también dice la etiqueta, lo que te falta por subir, los stash y en qué paso va un rebase.

**Lenguajes**: `python`, `node`, `go`, `rust`, `ruby`, `java`, `php`, `lua`, `perl`, `dotnet`, `dart`, `scala`, `haskell`, `elixir`, `zig`, y `package`, que es la versión del propio proyecto. Salen dentro de un proyecto de ese lenguaje. La versión se lee de archivos, así que si nada más se sabe corriendo el programa, sale la que pide el proyecto o nada.

**Nubes**: `kube`, `aws`, `beanstalk`, `azure`, `gcloud`, `googlecred` y `pulumi` salen mientras escribes una de sus órdenes. `terraform` sale con un workspace que no sea el de siempre.

**Tareas**: `docker` y `helm`, mientras escribes sus órdenes, y `todo` (todo.txt), `timew` y `task`.

### Lados y orden

```bash
nosh config set left machine,dir,vpn,git
nosh config set right result,target
```

Es lo mismo que las listas `left` y `right` del archivo, y salen en ese orden. Una pieza que esté en `pieces` y en ninguna lista se va al lado que le toque. Con dos renglones también hay `before` y `beside`: antes de la orden y a su derecha.

Si no cabe todo, primero se encoge lo que se puede y luego se va lo que menos importa. Lo que está mal es lo último que se quita. Con un solo renglón, lo de la derecha también se va quitando conforme escribes.

### Cada pieza a tu gusto

```toml
[piece.git]
detail = "full"

[piece.ram]
show = "always"
side = "right"

[piece.kube]
with = ["kubectl", "k9s"]   # solo con estas órdenes

[piece.kube.like]
"*prod*" = "error bold"     # según lo que diga
```

Todas tienen `side`, `show`, `icon`, `word`, `color`, `with` e `inside`, y varias tienen opciones propias. La lista está en [`PROMPT.md`](PROMPT.md#las-opciones-de-cada-una).

### Cómo se ve

El prompt se arma con unas cuantas cosas, y cada una se cambia por su lado:

| En la ventana | En el archivo | |
|---|---|---|
| Separador | `joint` | Lo que va entre dos piezas: nada, `>`, `❯`, `\|`, `/`, `·`, o el texto que tú quieras |
| Símbolo | `sign` | Lo que va antes de la orden, también con el que tú quieras |
| Relleno | `fill` | Lo que va detrás: nada, una banda de lado a lado, o un fondo por pieza |
| Logo | `mark` | El fantasma, el de tu distro o ninguno |
| Renglones | `rows` | Todo en uno, o la orden aparte |

Con relleno, el separador también puede ser el corte de un fondo con otro: recto, en punta, redondo o inclinado. En «Más» están los íconos, las palabras, el marco, las orillas y lo que llena el renglón en medio.

<p align="center">
  <img src="img/prompt-formas.png" width="100%" alt="Once prompts distintos, hechos con las mismas opciones">
</p>

Si no quieres empezar de cero, «Empezar de» trae cuatro ya armados, y en el archivo `layout` pone cualquiera de los once de la foto. Sus nombres y los valores de cada clave están en [`PROMPT.md`](PROMPT.md#la-forma).

`past` dice a qué se encogen los prompts que ya pasaron, y `keep` cuáles se quedan completos.

<p align="center">
  <img src="img/prompt-marcas.png" width="60%" alt="El logo: el fantasma, el de la distro o ninguno">
</p>

### Las paletas

Son `nosh`, `azules`, `rosa`, `fosforo`, `catppuccin`, `dracula`, `gruvbox`, `nord` y `tokyonight`, cada una para terminal oscura y clara. De ahí salen los colores del prompt, de la línea, de los buscadores y de `lsd` y `bat`. `accent`, `mine` y `error` van encima de la que escojas.

Para hacer una tuya basta con los colores que quieras cambiar:

```toml
palette = "noche"

[palettes.noche]
dark.accent = "#f2b84b"
dark.mine = "#7bd88f"
light.accent = "#8a5a00"
```

### La primera vez

En la primera terminal que abras sin tener ajustes se abre la ventana, y tu prompt ya está listo mientras. Empieza con lo mínimo: la carpeta y el símbolo. Por SSH, en un contenedor, como root o donde no hay pantalla sale el asistente en la terminal. Si cierras cualquiera de los dos te quedas con lo mínimo, y no vuelve a salir solo.

En `tmux`, `screen` y `zellij` no sale ninguno, porque a veces quien los abre es un script. Se queda para la primera terminal que abras fuera, o lo abres tú con `nosh config`. Con `NOSH_FIRST=0` no sale nunca.

### El asistente

Es `nosh config --tui`, para donde no hay pantalla. Todo está en una sola: arriba el prompt como va a quedar, y abajo lo que puede tener, cada cosa con su casilla. Con espacio la prendes o la apagas, y con `←` y `→` la mueves por el renglón, de un lado al otro. Si tecleas un nombre la buscas entre todas. Después vienen el separador, el símbolo, el logo, los íconos, el relleno, los renglones y la paleta. En el separador y en el símbolo puedes teclear el tuyo. `enter` guarda y `esc` sale sin escribir nada.

Nada más pregunta algo antes si la terminal no dice qué letra tiene.

<p align="center">
  <img src="img/asistente-piezas.png" width="70%" alt="El asistente: el prompt arriba, y abajo cada cosa con su casilla">
</p>

<p align="center">
  <img src="img/asistente-forma.png" width="49%" alt="El asistente al abrir: la carpeta y el símbolo">
  <img src="img/asistente-paleta.png" width="49%" alt="El asistente con la VPN a la izquierda, otro separador y relleno">
</p>

### La ventana

<p align="center">
  <img src="img/config-color.png" width="70%" alt="La ventana de nosh config, en Colores">
</p>

`nosh config` abre una ventana con todo lo que se puede cambiar. Arriba siempre hay una terminal de muestra, y lo que señalas se ve ahí antes de escogerlo. Cada clic se guarda en ese momento, y `Ctrl+Z` deshace.

Son cuatro lugares: Prompt, Colores, Comandos y Herramientas. En Prompt prendes lo que quieras ver y aparece arriba, en la terminal de muestra. Un texto tuyo primero lo escribes, y con eso queda prendido. De ahí mismo lo arrastras a otro lugar, o a la derecha, o al otro renglón si tienes dos, y si lo sueltas fuera se apaga. Un clic en una pieza abre su color, su ícono y sus opciones, y con teclear un nombre la buscas. Con el teclado, `Tab` llega a cada pieza, las flechas la mueven y `Supr` la apaga. Lo que casi nadie cambia está detrás de «Más», y «Restablecer» te deja otra vez con la carpeta y el símbolo.

Las cosas se mueven, y si tu escritorio pide que no, se quedan quietas. También lo apagas con `NOSH_MOTION=0`.

Donde no hay pantalla, como en un contenedor o por SSH, sale el asistente. Desde un script son `nosh config get`, `set` y `unset`, y `nosh config --reset` regresa lo del menú a como viene de fábrica.

### Si vienes de powerlevel10k

```bash
nosh config import              # lee ~/.p10k.zsh y enseña cómo quedaría
nosh config import --write      # lo deja puesto
```

También le puedes dar otro archivo. Lo lee como texto, no lo corre, así que las funciones que hayas escrito ahí se las salta. Te dice qué entendió, qué no tiene equivalente y por qué. Cambia nada más el prompt y los colores.

### El prompt instantáneo

El prompt normal sale cuando termina de cargar tu `.zshrc`. Para que salga desde que se abre la terminal, pon este renglón **al principio** del `.zshrc`. Es aparte del que va al final:

```zsh
[[ -r ~/.local/share/nosh/zsh/nosh.instant.zsh ]] && source ~/.local/share/nosh/zsh/nosh.instant.zsh
```

Mientras carga lo demás ya puedes escribir, y lo que imprima tu `.zshrc` sale arriba del primer prompt. Si también tienes el instantáneo de powerlevel10k gana el que esté primero, así que pon el de nosh arriba. Lo que haga preguntas o quiera la terminal para él solo, como un `exec tmux`, va antes del renglón. Los demás casos están en [`PROMPT.md`](PROMPT.md#que-salga-desde-el-primer-instante).

## `lsd` y `bat`

<p align="center">
  <img src="img/lsd.png" width="100%" alt="lsd como viene y con la paleta de nosh">
</p>

<p align="center">
  <img src="img/bat.png" width="100%" alt="bat como viene y con la paleta de nosh">
</p>

Si los tienes instalados salen con la paleta del prompt, y `LS_COLORS` también, que es lo que leen `tree`, `fd` y los menús de zsh. Las llaves, los `.kdbx`, los tickets y los `.ovpn` llevan el color del target.

Cada carpeta conocida sale con su ícono: `Dev`, `loot`, `scans`, `Finanzas`, `Respaldos`... Son unos 250 nombres, en español y en inglés, con o sin mayúsculas. Para las tuyas está `[list.icons]`, con el ícono o con el nombre de algo que ya tenga el que quieres, y `"*.nessus"` es para una extensión. `lsd` solo mira el nombre, así que un archivo que se llame igual sale con el mismo, y los enlaces siempre llevan el de enlace.

Lo que hace falta para eso queda en `~/.cache/nosh/tools/`: una carpeta por aspecto con los colores de `lsd`, y otra con el tema de `bat`. En `~/.config/lsd` y `~/.config/bat` no escribe nada, y tus opciones de cada uno se respetan. Los colores son de esa terminal: lo que corra `bat` por su lado, como `delta` o la vista de `fzf`, sale como siempre.

`bat` no acepta un tema suelto, hay que construirle su caché. Por eso nosh corre `bat cache --build` una vez por paleta, sin esperar a que termine. Tarda menos de un segundo, y mientras `bat` sale como lo tienes. Es el único programa que corre por su cuenta.

Las opciones están en Herramientas, en la ventana: «Lista de archivos» es `lsd`, con sus columnas, íconos, orden y fecha, y «Ver archivos» es `bat`, con sus números, cuadrícula y paginado. Mientras digan «Como lo tengas», mandan las tuyas.

Los alias `ls`, `ll`, `la`, `lt` y `cat` vienen apagados. En el asistente se prenden todos juntos, y en la ventana uno por uno.

## Cómo apagar cada cosa

| Para quitar | |
|---|---|
| El prompt completo | `NOSH_PROMPT=0` |
| El instantáneo | Borra su renglón del `.zshrc` |
| Lo que se abre la primera vez | `NOSH_FIRST=0` |
| Una pieza | Sácala en la ventana, o de `left`, `right` y `pieces` |
| Los íconos | `icons = "none"`, o `charset = "ascii"` si tu fuente no los tiene |
| Que se encoja lo pasado | `keep = "all"` |
| Los colores de `lsd`, `bat` y `LS_COLORS` | `NOSH_TOOLS=0`, o `lsd = false`, `bat = false` y `ls-colors = false` |

## Para el día a día

| Tecla | Qué hace |
|---|---|
| `Tab` | Flags, valores y subcomandos |
| `Ctrl + T` | Archivos de toda la máquina |
| `Ctrl + R` | Historial |
| `Alt + C` | Ir a una carpeta sin perder la línea |
| `Alt + I` | Wordlists |
| `Alt + O` | Targets. Con la línea vacía, lo deja como target |
| `Alt + E` | Plantillas |
| `Ctrl + X` `Ctrl + T` | La plantilla de lo que ya escribiste |

Dentro de un buscador, Tab marca varios, `Alt + Enter` va a la carpeta y `Ctrl + /` esconde la vista previa. En modo vi, `Alt + I`, `Alt + O` y `Alt + E` no se ponen solas; se escogen en la configuración.

| Comando | Qué hace |
|---|---|
| `target set 10.10.11.42` | Fija el target. También `add`, `rm`, `list` y `clear` |
| `eng new NOMBRE --scope A,B` | Empieza un engagement. También `use`, `close`, `list`, `show` y `rm` |
| `eng set NOMBRE=VALOR` | Una variable en todas las terminales |
| `eng scope add X`, `eng scope out X` | Lo que entra en el alcance y lo que no |
| `note TEXTO` | Una nota con hora, que sale en el reporte |
| `nosh log` | La bitácora. Filtra con `--since 2h`, `--tool nmap`, `--failed`, `--marked` |
| `nosh log mark 12 NOTA` | Marca la orden 12 como evidencia |
| `nosh log export -o reporte.md` | La bitácora en Markdown |
| `keep ORDEN` | La corre y guarda lo que escribe |
| `nosh tpl nmap udp` | Trae una plantilla |
| `nosh locate PALABRAS` | Busca archivos. Con `-d`, carpetas |
| `nosh config` | Los ajustes |
| `nosh status`, `nosh restart` | Cómo está el demonio, y reiniciarlo |

## Configuración

Casi todo se cambia con `nosh config`. Queda en `~/.config/nosh/config.toml`, y si lo editas a mano se aplica al guardar:

```toml
layout = "classic"        # classic, side, above, below, islands, trail, rail,
                          # whisper, crypt, ribbon, mist
mark = "logo"             # ghost, logo, none
left = ["machine", "dir", "vpn", "git"]
right = ["result", "target", "time"]
icons = "few"             # none, few, many
past = "arrow"            # a qué se encoge lo pasado: arrow, dot, time, none
keep = "none"             # cuáles se quedan completos: none, moved, all
slow = 10                 # desde cuántos segundos dice cuánto tardó
charset = "auto"          # auto, nerd, nerd2, unicode, ascii

palette = "nosh"          # nosh, azules, rosa, fosforo, catppuccin, dracula,
                          # gruvbox, nord, tokyonight, o una tuya
theme = "system"          # system, dark, light, ansi
accent = "blue"           # un nombre o un color, "#60a5fa"
commands = "vivid"        # los colores de la línea: vivid, soft, marked, off

lsd = true                # con la paleta de nosh
bat = true
ls-colors = true
list-columns = "git"      # auto, full, short, git, tiny, o una lista
alias-ls = false          # y alias-ll, alias-la, alias-lt, alias-cat

secrets = "mark"          # mark, drop (no guarda la línea), keep
hashes = "hide"           # hide, keep

wordlists = ["~/listas"]  # carpetas tuyas
locate-roots = ["/"]      # [] para no hacer índice
locate-skip = ["VMs", "~/fotos"]
fzf-keys = false          # true: Ctrl+T, Ctrl+R y Alt+C se quedan con fzf

[piece.time]
seconds = true

[piece.target.like]
"10.10.*" = "error bold"

[list.icons]              # el ícono, o el nombre de algo que ya lo tenga
Olmeca = "loot"
"*.nessus" = "scans"

[keys]
wordlists = "alt-w"       # files, history, dirs, wordlists, targets, templates
```

`nosh config check` dice qué renglón está mal, si hay alguno. `nosh config get CLAVE`, `set` y `unset` sirven para cualquier clave, menos las listas `wordlists`, `locate-roots` y `locate-skip`, que se escriben en el archivo. Cada clase de cosa que se resalta también se puede cambiar, en `[styles]`; la lista está en `KINDS`, en [`theme.rs`](../crates/nosh-config/src/theme.rs).

Con variables, antes del renglón de nosh en el `.zshrc`:

| Variable | |
|---|---|
| `NOSH_LANG=en` | En inglés. Si no la pones habla español, aunque tu sistema esté en otro idioma |
| `NOSH_HIGHLIGHT`, `NOSH_COMPLETE`, `NOSH_PICK`, `NOSH_ENGAGE`, `NOSH_HISTORY`, `NOSH_PROMPT`, `NOSH_TOOLS` | Con `0` se apaga esa parte |
| `NOSH_FIRST=0` | Que no se abra nada la primera vez |
| `NOSH_COMPLETE_SKIP=( curl )` | Deja esas herramientas con el completado de zsh |
| `NOSH_LAYOUT`, `NOSH_PALETTE`, `NOSH_LEFT`, `NOSH_LSD`, `NOSH_ALIAS_CAT`... | Una clave del archivo, solo para esa shell. Los guiones se vuelven `_` |
| `typeset -A NOSH_PIECE=( time.seconds true )` | Las opciones de una pieza, solo para esa shell |

Si usas nosbar, `target set` también le avisa a la barra. Con `nosbar = "off"` ya no.

## Qué tan rápido es

La meta es que ni una tecla ni un Enter esperen más de 5 ms. Todo se midió en un zsh de verdad, en una laptop con un Ryzen AI 7 350 (16 hilos), conectada a la corriente. Son milisegundos.

### El prompt

De Enter a que el prompt nuevo está en la pantalla, con un túnel y un engagement, 20 veces cada caso:

| | mediana | p95 | peor |
|---|---:|---:|---:|
| Las piezas de siempre, carpeta chica | 4.33 | 4.68 | 4.68 |
| Las piezas de siempre, 33 carpetas adentro | 5.01 | 5.22 | 5.26 |
| Las piezas de siempre, repo de 5,000 archivos | 4.88 | 5.80 | 6.62 |
| Todas las piezas, carpeta chica | 5.42 | 6.67 | 6.86 |
| Todas las piezas, 33 carpetas adentro | 5.86 | 6.60 | 6.62 |
| Todas las piezas, repo de 5,000 archivos | 5.72 | 6.31 | 6.92 |

Con todas prendidas se pasa de la meta. Lo que tarda en averiguarse llega después y corrige el prompt: hasta que ya no cambia son entre 1.2 y 1.6 ms más.

Abrir una terminal, 30 veces cada una, con powerlevel10k y los plugins de siempre en el `.zshrc`:

| | primer prompt: mediana | p95 | zsh ya lee el teclado: mediana | p95 |
|---|---:|---:|---:|---:|
| Con el prompt instantáneo | 4.1 | 4.4 | 87.2 | 90.4 |
| Con nosh, sin el instantáneo | 86.5 | 89.5 | 86.7 | 89.8 |
| Sin nosh | 92.8 | 98.1 | 93.0 | 98.4 |

O sea que el instantáneo no hace que zsh cargue más rápido, lo retrasa unas décimas. Lo que cambia es que ya ves el prompt y puedes ir escribiendo.

Estas dos tablas se tomaron con otras compilaciones corriendo en la misma laptop (carga de 5 a 6), entonces con la máquina tranquila deberían bajar, pero eso falta medirlo. Se repiten con `scripts/lab bench-prompt --all` y `scripts/lab bench-start`.

### Las teclas

Esto es de antes del prompt nuevo, con la máquina tranquila, y no se ha vuelto a medir:

| | mediana | p95 | peor | sin nosh (mediana) |
|---|---:|---:|---:|---:|
| Lo que cada tecla espera a nosh, hasta 200 letras | 0.10 | 0.32 | 0.45 | |
| De la tecla a que todo está dibujado, línea de 200 letras | 1.15 | 1.41 | 1.89 | 1.28 |
| Lo mismo con 2,000 letras | 1.82 | 2.29 | 3.10 | 62.30 |
| Tab en un flag | 3.51 | 3.81 | 4.48 | |
| Abrir `Ctrl+R` | 15.0 | 22.1 | 23.6 | |

"Sin nosh" es la misma shell con powerlevel10k y `zsh-syntax-highlighting`. Los colores llegan aparte y la tecla no los espera. Hay casos que sí se pasan de 5 ms: en otra medición, con líneas de 2,000 letras, los colores de una tecla tardaron 7.6, y buscando entre 1.4 millones de archivos la lista tarda hasta 18 en acomodarse. Con la CPU saturada también se pasa.

El demonio usa unos 7 MB con cinco terminales abiertas y nada de CPU si nadie escribe. Se cierra solo a los 30 minutos sin uso. Lo de las teclas lo puedes medir en tu máquina con `scripts/lab bench-day`.

## Las herramientas que conoce

Son 262, con más de 10,000 flags. La lista completa está en [`specs/COBERTURA.md`](../specs/COBERTURA.md), y no todas están igual de bien:

- **58 están revisadas** flag por flag contra su ayuda, con el tipo de cada valor y los textos en español. Ahí están nmap, ffuf, gobuster, sqlmap, nuclei, hashcat, curl y adb, entre otras.
- **203 son borradores** que salieron automáticamente de la ayuda de cada herramienta. Completan, pero casi todas las descripciones están en inglés, y en más de 100 no se marca un flag que no existe, porque no hay forma de asegurarlo.
- **1 está a medias.**

`nxc` es la que peor quedó: su borrador trae dos flags y ningún protocolo, así que casi no completa nada.

Cada herramienta es un JSON en `specs/tools`, y dice de qué versión y de dónde salió, y qué licencia tiene la herramienta. Para agregar una o arreglarla está `scripts/specs/`, que instala el paquete en un Kali desechable, le quita la red y lee su `--help`:

```bash
scripts/specs/contenedor.sh instala ffuf
echo ffuf | scripts/specs/contenedor.sh recoge /tmp/ayudas
scripts/specs/specs.py nueva /tmp/ayudas/ffuf.json
```

Cómo sigue de ahí, y el formato, viene en [`docs/SPECS.md`](SPECS.md).

## Lo que no hace

nosh no escanea y no se conecta a nada. Lee lo que escribes y los archivos de tu máquina. No tiene telemetría y nada de lo que escribes sale de ahí. Lo que guarda se queda en tu máquina: el historial y la bitácora, sin los secretos que reconoce, el índice de archivos, y qué carpetas y archivos usas más, para enseñarlos primero.

Tampoco corre programas por su cuenta, con una excepción: `bat cache --build`, una vez por paleta y en su propia carpeta, si tienes `bat` y no lo apagaste. Lo que dicen las piezas del prompt sale de archivos, de variables, de `/proc` y de `/sys`. Por eso hay cosas que no dice: tu IP pública, el nombre de la red Wi-Fi, la identidad real de AWS, o la versión de un lenguaje que nada más se sabe corriéndolo.

Ojo con los secretos: **los detecta a base de reglas y alguno se le va a pasar.** No ve una contraseña suelta en una herramienta que no conoce (`mitool ana Verano1`), ni la que escribes por error como si fuera un comando. Al revés también pasa, un identificador largo y revuelto puede salir tapado. Las notas y las variables de `eng set` se guardan tal cual, y lo que guardas con `keep` solo tapa lo que venía en la orden: si `secretsdump` te da hashes, ahí quedan.

Lo que todavía no está probado:

- Exegol y Debian. Las pruebas corren en Arch y en un contenedor de Kali.
- Con una VPN de verdad. El túnel de las pruebas es una interfaz inventada.
- El prompt nuevo en un kitty de verdad, en tmux, por SSH y en Kali. Las pruebas y las fotos son del laboratorio.
- El modo vi en uso diario.
- La pieza `android` con un teléfono conectado, y `ticket` con un ticket de un dominio real. Se probaron con archivos inventados, igual que las nubes y Jujutsu.
- La señal del Wi-Fi: hay drivers que ya no la escriben donde nosh la lee, y ahí la pieza dice nada más la interfaz.
- `lsd` y `bat` de versiones viejas, y `batcat` en Debian y Kali. Está probado con `lsd` 1.2.0 y `bat` 0.27.
- Los íconos de las Nerd Fonts viejas (`charset = "nerd2"`), que no se han visto en todas las piezas.
- Terminales que no sean kitty, y zsh más viejo que 5.9.
- SecLists completo y el índice con la máquina recién prendida, que va a tardar más.
- La ventana en KDE, y con dos monitores de distinta escala. No tiene soporte para lector de pantalla ni para táctil.

## Cómo está hecho

Es un binario estático en Rust y unos archivos de zsh. El binario trae adentro las specs, el demonio, los buscadores y los comandos. El demonio es uno por usuario, lo levanta la primera terminal, y zsh le habla por un socket sin esperar la respuesta. Si se muere, te queda tu zsh normal y sin errores en la pantalla. La ventana es otro binario.

| | |
|---|---|
| `zsh/` | El plugin: los hooks, las teclas y los widgets |
| `nosh-line`, `nosh-highlight` | Entender una línea de zsh, y clasificar lo que trae |
| `nosh-spec`, `nosh-complete` | Lo que se sabe de cada herramienta, el completado y las plantillas |
| `nosh-pick` | Los buscadores y el índice de archivos |
| `nosh-engage` | Engagements, bitácora y secretos |
| `nosh-prompt` | El prompt: las piezas y cómo se dibujan |
| `nosh-config`, `nosh-preview` | Los ajustes, y las muestras que enseñan |
| `nosh-window`, `nosh-config-window`, `nosh-config-wizard` | La ventana y el asistente |
| `nosh-import` | Leer una configuración de powerlevel10k |
| `nosh-tools` | `lsd`, `bat` y `LS_COLORS` con la paleta |
| `nosh-core`, `nosh-daemon` | El socket y lo que comparten todos |
| `nosh-lab` | El laboratorio de las pruebas |

Lo que se dicen zsh y el demonio está en [`docs/PROTOCOLO.md`](PROTOCOLO.md).

## Desarrollo

```bash
scripts/check                       # formato, clippy, compilar y todas las pruebas
scripts/lab type 'nmap -sV 10.10'   # escribe eso en un zsh aparte y enseña cómo queda
scripts/in-kali                     # las pruebas en un contenedor de Kali
scripts/fotos                       # vuelve a tomar las fotos de docs/img
```

Las pruebas usan un zsh de verdad, y ahí un Enter de más podría lanzar un escaneo. Por eso el laboratorio está sellado: cada shell corre en un home temporal, sin red, y con un `PATH` donde `nmap` y todas las demás son scripts que solo dicen cómo las llamaron. Si no puede quitarse la red, no arranca. Déjalo así aunque una prueba pida lo contrario.

- **Un clasificador nuevo** va en `crates/nosh-highlight/src/classify/`, y su estilo en `KINDS`, en `crates/nosh-config/src/theme.rs`.
- **Una herramienta nueva** es una spec: [`docs/SPECS.md`](SPECS.md).
- **Una pieza o una forma del prompt**: está en [PROMPT.md](PROMPT.md).
- **Una petición nueva al demonio** se explica al final de [`docs/PROTOCOLO.md`](PROTOCOLO.md).

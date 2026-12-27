<h1 align="center">nosh</h1>

<p align="center">Una capa de pentesting para zsh, escrita en Rust.</p>

<p align="center">
  <img src="https://img.shields.io/badge/zsh-5.9+-3f86f0?style=for-the-badge&logo=zsh&logoColor=white&labelColor=1b1c1f" alt="zsh 5.9 o más nuevo">
  <img src="https://img.shields.io/badge/Linux-x86__64-3f86f0?style=for-the-badge&logo=linux&logoColor=white&labelColor=1b1c1f" alt="Linux x86_64">
  <img src="https://img.shields.io/badge/Rust-3f86f0?style=for-the-badge&logo=rust&logoColor=white&labelColor=1b1c1f" alt="Rust">
</p>

---

Tu zsh sigue siendo tu zsh. nosh le agrega el resaltado de la línea, el completado de las herramientas, plantillas de comandos, buscadores para wordlists y archivos, engagements con su target y su bitácora, y un prompt propio.

<p align="center">
  <img src="docs/img/primer-minuto.png" width="100%" alt="Una terminal con nosh: se crea un engagement, se fija el target, corren nmap y nxc, y en el historial la contraseña quedó como $NOSH_SECRET_1">
</p>

Todo lo que sale en las fotos es inventado: los hosts, las contraseñas y lo que contestan las herramientas.

## Instalación

```bash
git clone https://github.com/Nosfeik/Nosh ~/Nosh
cd ~/Nosh
scripts/cargo build --release
scripts/install --real ~
```

El último comando imprime un renglón, y ese va **al final** de tu `.zshrc`, después de powerlevel10k, de los plugins y de `compinit`:

```zsh
[[ -r ~/.local/share/nosh/zsh/nosh.plugin.zsh ]] && source ~/.local/share/nosh/zsh/nosh.plugin.zsh
```

Abre otra terminal y ya. Se pone en tu usuario, no pide `sudo` y no le mueve nada a tu `.zshrc`.

> [!IMPORTANT]
> Necesitas Linux x86_64, zsh 5.9 o más nuevo y, para compilar, Rust 1.95 o más nuevo con un compilador de C. El binario sale estático, así que también hace falta la glibc estática: en Arch y en Debian ya viene con `glibc` y `libc6-dev`, y en Fedora es `glibc-static`. En la terminal usa una [Nerd Font](https://www.nerdfonts.com) para los íconos.

La ventana de ajustes corre en Wayland y en X11, y no necesita GTK ni Qt.

`--real` es para que no instales en tu home por accidente: sin eso, el script nada más acepta otra carpeta. Si quieres empezar con el prompt como sale en las fotos, con el logo de tu distro, agrégale la configuración de ejemplo. Solo la copia si todavía no tienes una:

```bash
scripts/install --real --config config/ejemplo-clasico.toml ~
```

Para actualizar:

```bash
git pull && scripts/cargo build --release && scripts/install --real ~ && nosh restart
```

### ¿Qué le mueve a mi shell?

- **El prompt.** Toma el lugar de powerlevel10k. Con `NOSH_PROMPT=0` te quedas con el tuyo.
- **Los colores de la línea.** Los pone nosh en lugar de `zsh-syntax-highlighting`. Si el demonio de nosh no contesta, vuelve a pintar el plugin, así que déjalo cargado.
- **`Ctrl+T`, `Ctrl+R` y `Alt+C`.** Abren los buscadores de nosh y no los de fzf. Con `fzf-keys = true` en la configuración regresan a fzf.
- **Tab.** Solo cambia en las herramientas que nosh conoce; en lo demás contesta el completado de zsh.
- **El historial.** Las contraseñas, los tokens y los hashes ya no se guardan.
- **Órdenes nuevas.** `target`, `eng`, `note` y `keep`, si esos nombres están libres.

`zsh-autosuggestions` sigue funcionando igual.

La primera vez también hace un índice con los nombres de tus archivos, para buscarlos rápido. Queda en `~/.cache/nosh` y solo tú lo puedes leer. En una máquina con 1.4 millones de archivos pesa 32 MB. Si no lo quieres, `locate-roots = []`.

### Apagarlo o quitarlo

| | |
|---|---|
| `NOSH=0` escrito en una terminal | En el siguiente prompt esa terminal regresa a como estaba. `unset NOSH` lo prende otra vez |
| `NOSH=0` antes del renglón, en el `.zshrc` | nosh no carga nada |
| `scripts/uninstall --real ~` | Quita el programa, la configuración y los índices. Tus engagements se quedan y te dice dónde están; con `--engagements` también los borra |

El renglón del `.zshrc` lo quitas tú, aunque si se queda no hace nada. Si lo pusiste en `~/.zshrc.local`, de ahí sí lo quita el script.

### En un contenedor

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

### Resaltado

<p align="center">
  <img src="docs/img/resaltado.png" width="100%" alt="Doce líneas de un día normal, resaltadas">
</p>

Distingue lo que importa en un pentest: IPs, rangos, puertos, dominios, URLs, usuarios, hashes, paquetes de Android, headers, payloads, wordlists y dónde va el `FUZZ`. También separa lo tuyo de lo del target, por ejemplo tu `LHOST` y la IP que estás atacando, y reconoce las contraseñas.

Y marca lo que está mal antes de que le des Enter: el comando que no existe, el flag que esa herramienta no tiene, la wordlist que no está donde dices, la comilla que se quedó abierta. También señala un host que no está en el alcance del engagement. En las líneas que van dentro de otra (`bash -c '...'`, `ssh host '...'`, `docker exec`) hace lo mismo.

### Completado

<p align="center">
  <img src="docs/img/completado.png" width="100%" alt="Los flags de gobuster dir, cada uno con su descripción">
</p>

Tab enseña los flags con lo que hace cada uno. Salen primero los obligatorios que te faltan, y los que ya pusiste no se repiten. Después de un flag ofrece lo que va ahí: wordlists si pide una wordlist, tus interfaces con su IP, los hosts de `/etc/hosts`, los targets del engagement o los `.apk` de la carpeta.

<p align="center">
  <img src="docs/img/completado-valores.png" width="100%" alt="Después de -w en ffuf salen las wordlists de directorios">
</p>

Las tablas se buscan por nombre. `hashcat -m kerbe` y Tab te da los modos de Kerberos, y si en la línea ya está el hash o su archivo, te ofrece nada más los modos que le quedan. Igual con los formatos de john, los scripts de nmap y los tampers de sqlmap.

<p align="center">
  <img src="docs/img/completado-tabla.png" width="100%" alt="Los modos de hashcat que tienen que ver con Kerberos">
</p>

### Plantillas

<p align="center">
  <img src="docs/img/plantilla.png" width="100%" alt="La plantilla de servicios de nmap, con el target puesto y el hueco de los puertos a medio llenar">
</p>

Son 172 líneas completas con huecos. Escribes `nmap servicios` y `Ctrl+X Ctrl+T`, o las buscas con `Alt+E`. Lo que ya se sabe, como el target, llega puesto. Con Tab pasas al siguiente hueco, con Shift+Tab regresas, y si te falta uno, Enter no corre la línea: te lleva a él.

### Buscadores

<p align="center">
  <img src="docs/img/wordlists.png" width="100%" alt="El buscador de wordlists, ya filtrado a las de directorios">
</p>

`Alt+I` abre tus wordlists, ya filtradas según el flag donde estás, con cuántas líneas tienen y qué traen. Conoce las de SecLists y le puedes agregar tus carpetas.

<p align="center">
  <img src="docs/img/locate.png" width="49%" alt="Buscar un archivo de toda la máquina">
  <img src="docs/img/historial.png" width="49%" alt="Buscar en el historial">
</p>

`Ctrl+T` busca archivos en toda la máquina y `Ctrl+R` en el historial, con la hora de cada orden y la carpeta donde la corriste, si fue con nosh prendido. Se escribe como en fzf: `raft med`, `'exacto`, `^inicio`, `fin$`, `!sin`. En scripts es `nosh locate`, y a `nosh pick` le puedes mandar cualquier lista por un pipe.

### Engagements

<p align="center">
  <img src="docs/img/dos-terminales.png" width="100%" alt="El target se fija en una terminal y la otra ya lo tiene">
</p>

`target set 10.10.11.42` exporta `$TARGET` en todas las terminales abiertas. Si le das un puerto o una URL, también `$RPORT` y `$URL`. `$LHOST` es la IP de tu lado en el túnel que lleva a ese target.

Con `eng new olmeca --scope 10.10.11.0/24` empiezas un engagement, que junta los targets, el alcance, las variables, las notas y la bitácora.

<p align="center">
  <img src="docs/img/bitacora.png" width="100%" alt="La bitácora: cada orden con su hora, cuánto tardó, el target y cómo terminó">
</p>

La bitácora anota cada orden con su hora, su duración, el target y el código de salida. La orden queda escrita desde que empieza, así que si se apaga la laptop a medio escaneo no la pierdes. `nosh log export -o reporte.md` la saca en Markdown para el reporte, con el alcance, las notas y lo que marcaste como evidencia. Si corres algo con `keep` adelante (`keep nmap -sV $TARGET`), también guarda lo que escribió.

Son archivos de texto en `~/.local/share/nosh/engagements` y se pueden editar a mano.

### Contraseñas fuera del historial

<p align="center">
  <img src="docs/img/secreto.png" width="100%" alt="La contraseña de nxc queda en el historial como $NOSH_SECRET_2, y la línea se puede volver a correr">
</p>

Cuando una línea trae una contraseña, un token o un hash, en el historial y en la bitácora queda `$NOSH_SECRET_2` en su lugar. En esa terminal la variable tiene el valor, entonces puedes traer la línea con la flecha y volver a correrla.

En otra terminal, o al día siguiente, esa variable está vacía. La herramienta corre sin contraseña y no te avisa.

### Prompt

<p align="center">
  <img src="docs/img/prompt-formas.png" width="49%" alt="Las cuatro formas del prompt">
  <img src="docs/img/prompt-marcas.png" width="49%" alt="Las marcas: el fantasma, el logo de la distro o ninguna">
</p>

Tiene cuatro formas: en un renglón, con todo a la derecha, en una barra arriba de la orden o en un renglón abajo. La de fábrica es la de un renglón, que es la que uso. La marca puede ser el fantasma, el logo de tu distro o ninguna.

Enseña la carpeta, git, la IP de la VPN, el target, si estás en un contenedor o por SSH, y si lo último falló o tardó mucho. Lo que está a la derecha se va quitando conforme escribes, y los prompts que ya pasaron se encogen. Git lo lee sin correr `git`, porque un `.git` que bajaste de un target puede traer comandos en su configuración.

### Configurador

<p align="center">
  <img src="docs/img/config-forma.png" width="49%" alt="La ventana de nosh config, en Forma">
  <img src="docs/img/config-color.png" width="49%" alt="La ventana de nosh config, en Color">
</p>

`nosh config` abre una ventana con las formas, las piezas y los colores. Cada clic se guarda en ese momento y las terminales abiertas cambian solas. `Ctrl+Z` deshace.

Donde no hay pantalla, como en un contenedor o por SSH, sale un asistente en la terminal. También lo puedes pedir con `nosh config --tui`.

<p align="center">
  <img src="docs/img/config-terminal.png" width="70%" alt="El asistente en la terminal">
</p>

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
layout = "classic"        # classic, side, above, below
mark = "logo"             # ghost, logo, none
pieces = ["result", "machine", "dir", "git", "vpn", "target"]
past = "arrow"            # a qué se encoge lo pasado: arrow, dot, time, none
slow = 10                 # desde cuántos segundos dice cuánto tardó
theme = "system"          # system, dark, light, ansi
accent = "blue"           # un nombre o un color, "#60a5fa"
commands = "vivid"        # los colores de la línea: vivid, soft, marked, off

secrets = "mark"          # mark, drop (no guarda la línea), keep
hashes = "hide"           # hide, keep

wordlists = ["~/listas"]  # carpetas tuyas
locate-roots = ["/"]      # [] para no hacer índice
locate-skip = ["VMs", "~/fotos"]
fzf-keys = false          # true: Ctrl+T, Ctrl+R y Alt+C se quedan con fzf

[keys]
wordlists = "alt-w"       # files, history, dirs, wordlists, targets, templates
```

`nosh config check` dice qué renglón está mal, si hay alguno. Cada clase de cosa que se resalta también se puede cambiar, en `[styles]`; la lista está en `KINDS`, en [`theme.rs`](crates/nosh-config/src/theme.rs).

Con variables, antes del renglón de nosh en el `.zshrc`:

| Variable | |
|---|---|
| `NOSH_LANG=en` | En inglés. Si no la pones habla español, aunque tu sistema esté en otro idioma |
| `NOSH_HIGHLIGHT`, `NOSH_COMPLETE`, `NOSH_PICK`, `NOSH_ENGAGE`, `NOSH_HISTORY`, `NOSH_PROMPT` | Con `0` se apaga esa parte |
| `NOSH_COMPLETE_SKIP=( curl )` | Deja esas herramientas con el completado de zsh |
| `NOSH_ACCENT`, `NOSH_LAYOUT`, `NOSH_THEME`... | Una clave del archivo, solo para esa shell |

Si usas nosbar, `target set` también le avisa a la barra. Con `nosbar = "off"` ya no.

## Qué tan rápido es

La meta era que ninguna tecla esperara más de 5 ms. Esto es lo que se midió en una laptop con un Ryzen AI 7 350 (16 hilos), en un zsh de verdad con powerlevel10k, los plugins de siempre, un engagement activo y todo nosh prendido. Son milisegundos:

| | mediana | p95 | peor | sin nosh (mediana) |
|---|---:|---:|---:|---:|
| Lo que cada tecla espera a nosh, hasta 200 letras | 0.10 | 0.32 | 0.45 | |
| De la tecla a que todo está dibujado, línea de 200 letras | 1.15 | 1.41 | 1.89 | 1.28 |
| Lo mismo con 2,000 letras | 1.82 | 2.29 | 3.10 | 62.30 |
| Tab en un flag | 3.51 | 3.81 | 4.48 | |
| De Enter al siguiente prompt | 3.05 | 3.71 | 4.37 | 8.84 |
| Abrir `Ctrl+R` | 15.0 | 22.1 | 23.6 | |
| Abrir una terminal | 40.8 | 44.1 | 46.0 | 43.2 |

"Sin nosh" es la misma shell con powerlevel10k y `zsh-syntax-highlighting`. Parte de lo que gana en el Enter no es del prompt: nosh le pide a `zsh-autosuggestions` que no se vuelva a acomodar en cada línea, y eso solo son unos 5 ms.

Los colores llegan aparte y la tecla no los espera. Hay casos que sí se pasan de 5 ms: en otra medición, con líneas de 2,000 letras, los colores de una tecla tardaron 7.6, y buscando entre 1.4 millones de archivos la lista tarda hasta 18 en acomodarse. Con la CPU saturada también se pasa.

El demonio usa unos 7 MB con cinco terminales abiertas y nada de CPU si nadie escribe. Se cierra solo a los 30 minutos sin uso. Lo puedes medir en tu máquina con `scripts/lab bench-day`.

## Las herramientas que conoce

Son 262, con más de 10,000 flags. La lista completa está en [`specs/COBERTURA.md`](specs/COBERTURA.md), y no todas están igual de bien:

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

Cómo sigue de ahí, y el formato, viene en [`docs/SPECS.md`](docs/SPECS.md).

## Lo que no hace

nosh no corre herramientas por su cuenta, no escanea y no se conecta a nada. Lee lo que escribes y los archivos de tu máquina. No tiene telemetría y nada de lo que escribes sale de ahí. Lo que guarda se queda en tu máquina: el historial y la bitácora, sin los secretos que reconoce, el índice de archivos, y qué carpetas y archivos usas más, para enseñarlos primero.

Ojo con los secretos: **los detecta a base de reglas y alguno se le va a pasar.** No ve una contraseña suelta en una herramienta que no conoce (`mitool ana Verano1`), ni la que escribes por error como si fuera un comando. Al revés también pasa, un identificador largo y revuelto puede salir tapado. Las notas y las variables de `eng set` se guardan tal cual, y lo que guardas con `keep` solo tapa lo que venía en la orden: si `secretsdump` te da hashes, ahí quedan.

Lo que todavía no está probado:

- Exegol y Debian. Las pruebas corren en Arch y en un contenedor de Kali.
- Con una VPN de verdad. El túnel de las pruebas es una interfaz inventada.
- tmux, SSH y el modo vi en uso diario. En tmux solo se vio que abre y dibuja bien.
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
| `nosh-prompt` | El prompt |
| `nosh-config`, `nosh-window`, `nosh-config-wizard` | Los ajustes, la ventana y el asistente |
| `nosh-core`, `nosh-daemon` | El socket y lo que comparten todos |
| `nosh-lab` | El laboratorio de las pruebas |

Lo que se dicen zsh y el demonio está en [`docs/PROTOCOLO.md`](docs/PROTOCOLO.md).

## Desarrollo

```bash
scripts/check                       # formato, clippy, compilar y todas las pruebas
scripts/lab type 'nmap -sV 10.10'   # escribe eso en un zsh aparte y enseña cómo queda
scripts/in-kali                     # las pruebas en un contenedor de Kali
scripts/fotos                       # vuelve a tomar las fotos de este README
```

Las pruebas usan un zsh de verdad, y ahí un Enter de más podría lanzar un escaneo. Por eso el laboratorio está sellado: cada shell corre en un home temporal, sin red, y con un `PATH` donde `nmap` y todas las demás son scripts que solo dicen cómo las llamaron. Si no puede quitarse la red, no arranca. Déjalo así aunque una prueba pida lo contrario.

- **Un clasificador nuevo** va en `crates/nosh-highlight/src/classify/`, y su estilo en `KINDS`, en `crates/nosh-config/src/theme.rs`.
- **Una herramienta nueva** es una spec: [`docs/SPECS.md`](docs/SPECS.md).
- **Una pieza del prompt** se agrega en `Piece`, en `crates/nosh-config/src/section/prompt.rs`, y se dibuja en `crates/nosh-prompt/src/draw/`.
- **Una petición nueva al demonio** se explica al final de [`docs/PROTOCOLO.md`](docs/PROTOCOLO.md).

## Licencia

Todavía no la defino. Mientras tanto, todos los derechos reservados.

<h1 align="center">nosh</h1>

<p align="center">Una capa de pentesting para zsh, escrita en Rust.</p>

<p align="center">
  <img src="https://img.shields.io/badge/zsh-5.9+-3f86f0?style=for-the-badge&logo=zsh&logoColor=white&labelColor=1b1c1f" alt="zsh 5.9 o más nuevo">
  <img src="https://img.shields.io/badge/Linux-x86__64-3f86f0?style=for-the-badge&logo=linux&logoColor=white&labelColor=1b1c1f" alt="Linux x86_64">
  <img src="https://img.shields.io/badge/Rust-3f86f0?style=for-the-badge&logo=rust&logoColor=white&labelColor=1b1c1f" alt="Rust">
</p>

---

<p align="center">
  <img src="docs/img/primer-minuto.png" width="100%" alt="Una terminal con nosh: se crea un engagement, se fija el target, corren nmap y nxc, y en el historial la contraseña quedó como $NOSH_SECRET_1">
</p>

Tu zsh sigue siendo tu zsh. nosh le agrega colores, completado y buscadores que entienden las herramientas de pentesting, y se acuerda del target y de lo que has corrido. Si se cae, te queda tu zsh normal.

Los datos de las fotos son inventados.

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
> Necesitas Linux x86_64, zsh 5.9, Rust 1.95 (o más nuevos), un compilador de C y la glibc estática, que en Fedora es `glibc-static`. Para los íconos, una [Nerd Font](https://www.nerdfonts.com).

Para actualizar: `git pull && scripts/cargo build --release && scripts/install --real ~ && nosh restart`

Para apagarlo en una terminal escribe `NOSH=0`. Para quitarlo es `scripts/uninstall --real ~`, que te deja tus engagements, y el renglón del `.zshrc` lo borras tú.

## Qué hace

**Resaltado.** Distingue IPs, dominios, hashes, payloads y wordlists, y separa lo tuyo de lo del target. Antes de que le des Enter marca el comando que no existe, el flag que esa herramienta no tiene o el host fuera del alcance.

<p align="center">
  <img src="docs/img/resaltado.png" width="100%" alt="Doce líneas de un día normal, resaltadas">
</p>

**Completado.** Tab enseña los flags con lo que hace cada uno, y después de un flag lo que va ahí: wordlists, tus interfaces, los targets. Los modos de hashcat y los scripts de nmap se buscan por nombre.

<p align="center">
  <img src="docs/img/completado.png" width="100%" alt="Los flags de gobuster dir, cada uno con su descripción">
</p>

**Plantillas.** Son 172 líneas completas con huecos, y el target ya llega puesto. Escribes `nmap servicios` y `Ctrl+X Ctrl+T`, o las buscas con `Alt+E`.

**Buscadores.** Para tus wordlists, los archivos de toda la máquina y el historial. Se escribe como en fzf, y `Ctrl+T`, `Ctrl+R` y `Alt+C` ahora abren estos.

<p align="center">
  <img src="docs/img/wordlists.png" width="100%" alt="El buscador de wordlists, ya filtrado a las de directorios">
</p>

**Engagements y bitácora.** `target set 10.10.11.42` exporta `$TARGET` en todas las terminales abiertas. Con un engagement activo, cada orden queda anotada con su hora, cuánto tardó y cómo terminó, y la bitácora sale en Markdown para el reporte.

**Secretos fuera del historial.** Si la línea trae una contraseña, un token o un hash, en el historial y en la bitácora queda `$NOSH_SECRET_2` en su lugar. En esa terminal la puedes volver a correr; en otra la variable está vacía.

**Prompt.** Enseña la carpeta, git, la IP de la VPN, el target y si lo último falló. Toma el lugar de powerlevel10k; con `NOSH_PROMPT=0` te quedas con el tuyo.

**`nosh config`.** Una ventana para cambiar la forma, las piezas y los colores, y las terminales abiertas cambian solas. Por SSH o en un contenedor sale un asistente en la terminal.

<p align="center">
  <img src="docs/img/config-forma.png" width="80%" alt="La ventana de nosh config, en Forma">
</p>

## Teclas y comandos

| Tecla | Qué hace |
|---|---|
| `Tab` | Flags, valores y subcomandos |
| `Ctrl + T` | Archivos de toda la máquina |
| `Ctrl + R` | Historial |
| `Alt + C` | Ir a una carpeta sin perder la línea |
| `Alt + I` | Wordlists |
| `Alt + O` | Targets. Con la línea vacía, lo deja como target |
| `Alt + E` | Plantillas |

| Comando | Qué hace |
|---|---|
| `target set 10.10.11.42` | Fija el target |
| `eng new NOMBRE --scope A,B` | Empieza un engagement |
| `note TEXTO` | Una nota con hora, que sale en el reporte |
| `keep ORDEN` | La corre y guarda lo que escribe |
| `nosh log` | La bitácora |
| `nosh log export -o reporte.md` | La bitácora en Markdown |
| `nosh locate PALABRAS` | Busca archivos |
| `nosh config` | Los ajustes |

## Lo que no hace

- No corre herramientas por su cuenta, no escanea y no se conecta a nada. Tampoco tiene telemetría.
- Los secretos los detecta a base de reglas y alguno se le va a pasar.
- De las 262 herramientas que conoce, 58 están revisadas. Las demás son borradores que salieron de su ayuda.
- Solo está probado en Arch y en un contenedor de Kali.

Lo demás (contenedores, configuración, velocidad, cómo agregar una herramienta) está en [`docs/DETALLES.md`](docs/DETALLES.md).

## Licencia

Todavía no la defino. Mientras tanto, todos los derechos reservados.

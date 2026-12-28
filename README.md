<h1 align="center">nosh</h1>

<p align="center">Una capa de pentesting para zsh, escrita en Rust.</p>

<p align="center">
  <img src="docs/img/primer-minuto.png" width="100%" alt="Una terminal con nosh: se crea un engagement, se fija el target, corren nmap y nxc, y en el historial la contraseña quedó como $NOSH_SECRET_1">
</p>

Tu zsh sigue siendo tu zsh. nosh le agrega:

- **Resaltado** que distingue IPs, dominios, puertos y hashes, y marca el comando o el flag que no existe.
- **Completado** de más de 260 herramientas, con lo que hace cada flag.
- **Buscadores** para wordlists, archivos e historial.
- **Target y engagements**, con una bitácora de lo que corres y las contraseñas fuera del historial.
- **Un prompt** que armas tú: prendes lo que quieres ver (la IP de la VPN, el target, git) y lo acomodas.

## Instalación

```bash
git clone https://github.com/Nosfeik/Nosh ~/Nosh
cd ~/Nosh
scripts/cargo build --release
scripts/install --real ~
```

El último comando imprime un renglón; ponlo al final de tu `.zshrc` y abre otra terminal.

Necesitas Linux x86_64, zsh 5.9, Rust 1.95 y una [Nerd Font](https://www.nerdfonts.com).

## Configurarlo

```bash
nosh config
```

<p align="center">
  <img src="docs/img/config-piezas.png" width="80%" alt="La ventana de nosh config: arriba el prompt, y abajo lo que se puede prender">
</p>

Por SSH o en un contenedor sale lo mismo en la terminal. Para apagarlo, `NOSH=0`.

Todo lo demás está en [`docs/DETALLES.md`](docs/DETALLES.md): las teclas y los comandos, qué le mueve a tu shell, lo que no hace y lo que falta probar.

## Licencia

Todavía no la defino. Mientras tanto, todos los derechos reservados.

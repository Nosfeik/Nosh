#!/usr/bin/env bash
# Collect the help of tools inside a throwaway Kali container.
#
#   contenedor.sh instala paquete...      start the container if needed and install packages, only to read their help
#   contenedor.sh recoge DESTINO < lista  cut the container's network, read the help of each tool of the list, copy it to DESTINO
#   contenedor.sh quita                   remove the container
#
# The help is always read with the network cut, and no tool is ever given a target.
set -euo pipefail
nombre=nosh-specs-kali
imagen=kalilinux/kali-rolling:latest
aqui=$(cd "$(dirname "$0")" && pwd)

arriba() {
  docker inspect "$nombre" >/dev/null 2>&1 ||
    docker run -d --name "$nombre" --label nosh=specs --memory 6g --cpus 8 "$imagen" sleep infinity >/dev/null
}
red() { # con | sin
  if [ "$1" = con ]; then docker network connect bridge "$nombre" 2>/dev/null || true
  else docker network disconnect bridge "$nombre" 2>/dev/null || true; fi
}

case ${1:-} in
  instala)
    shift; arriba; red con
    docker exec "$nombre" bash -c 'apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "$@"' _ "$@" ;;
  recoge)
    destino=${2:?falta el destino}; arriba; red sin
    if docker exec "$nombre" bash -c 'exec 3<>/dev/tcp/1.1.1.1/53' 2>/dev/null; then echo "el contenedor sigue con red" >&2; exit 1; fi
    docker cp -q "$aqui/." "$nombre:/root/specs"
    docker exec "$nombre" rm -rf /root/ayudas
    docker exec -i "$nombre" python3 /root/specs/recoger.py /root/ayudas -
    mkdir -p "$destino"; docker cp -q "$nombre:/root/ayudas/." "$destino" ;;
  quita) docker rm -f "$nombre" ;;
  *) sed -n '2,8p' "$0"; exit 2 ;;
esac

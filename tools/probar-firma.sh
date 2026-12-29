#!/usr/bin/env bash
# Prueba el complemento de firma con una tarjeta y una autoridad de mentira, sin salir de la computadora.
set -euo pipefail
cd "$(dirname "$0")/.."
. tools/turnos.sh
tools/en-docker.sh bash -c 'cd complementos && cargo build -q -p tarjeta-falsa &&
  cargo test -p pidi-firma -p pidi-firma-movil --features pidi-firma/pruebas,pidi-firma-movil/pruebas --lib --bins >&2 &&
  cargo test -p pidi-firma -p pidi-firma-movil --features pidi-firma/pruebas,pidi-firma-movil/pruebas --no-run --message-format=json' \
  >.cache/pruebas-firma.json
cual() { sed -n 's/.*"name":"'"$1"'".*"executable":"\([^"]*\)".*/\1/p' .cache/pruebas-firma.json | tail -1; }
tarjeta=$(cual con_tarjeta); telefono=$(cual con_telefono); movil=$(cual con_gaudi)
modulo=/src/target/debug/libtarjeta_falsa.so
[[ $tarjeta && $telefono && $movil ]] || { echo "No se compilaron las pruebas"; exit 1; }
docker build -q --target firmas -t pidi-firmas tools >/dev/null
mesa=.cache/autoridad; rm -rf "$mesa"; mkdir -p "$mesa"
pdfium=terceros/pdfium/linux-x64/lib/libpdfium.so
docker run --rm --init --network none --memory=1g --cpus="$(nucleos 2)" --user "$(id -u):$(id -g)" -v "$PWD:/src" -w /src \
  -e PIDI_PRUEBA_MODULO="$modulo" -e PIDI_PRUEBA_PDFIUM="/src/$pdfium" pidi-firmas \
  bash -c '/venv/bin/python tools/autoridad.py "$1" -- bash -c "$2 --test-threads=1 && $3 --test-threads=1 && $4 --test-threads=1" && /venv/bin/python tools/validar-firmados.py "$1" "$1/firmados"' \
  _ "/src/$mesa" "$tarjeta" "$telefono" "$movil"

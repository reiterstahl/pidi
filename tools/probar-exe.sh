#!/usr/bin/env bash
# Corre con Wine las pruebas de Pidi compiladas para Windows. Deja los .exe en .cache/pruebas-windows.
set -euo pipefail
cd "$(dirname "$0")/.."
. tools/turnos.sh
W=x86_64-pc-windows-gnu
tools/en-docker.sh cargo test --locked --target $W -p pidi -p pidi-nucleo --no-run --message-format=json 2>.cache/registro/exe |
  python3 -c 'import json, sys
for l in sys.stdin:
    e = json.loads(l)
    if e.get("executable") and e["profile"]["test"]: print(e["target"]["name"], e["executable"])' >.cache/registro/exe-lista ||
  { cat .cache/registro/exe; exit 1; }
rm -rf .cache/pruebas-windows; mkdir -p .cache/pruebas-windows
while read -r nombre ruta; do cp "${ruta/#\/src/.}" ".cache/pruebas-windows/$nombre.exe"; done <.cache/registro/exe-lista
openssl x509 -inform der -in muestras/firmas/raiz.cer -out .cache/raiz.pem
# Todos a la vez. Cada uno tiene que llegar a su «test result: ok»: si se corta a la mitad, no vale. Un «panicked» suelto
# no alcanza para darlo por malo, porque hay pruebas que hacen caer un hilo a propósito.
timeout -k 5 330 docker run --rm --init --network none --memory=2g "${CUIDADO[@]}" "${PARA_WINE[@]}" --cpus="$(nucleos 4)" --user "$(id -u):$(id -g)" \
  -e HOME=/tmp/casa -e LC_ALL=C.UTF-8 -e WINEDEBUG=-all -v "$PWD:/src:ro" \
  -v "$PWD/.cache/raiz.pem:/etc/ssl/certs/ca-certificates.crt:ro" pidi-probar bash -c '
    mkdir -p $HOME; (Xvfb :9 -screen 0 1920x1080x24 >/dev/null 2>&1 &); export DISPLAY=:9; sleep 1
    wineboot -i >/dev/null 2>&1; cd /src/crates/nucleo; fallo=0
    for e in /src/.cache/pruebas-windows/*.exe; do
      n=$(basename "$e"); (timeout 300 wine "$e" --nocapture >"/tmp/$n.txt" 2>&1; echo "$?" >"/tmp/$n.salida") &
    done; wait $(jobs -p)
    for e in /src/.cache/pruebas-windows/*.exe; do
      n=$(basename "$e"); echo "== $n"; tr -d "\r" <"/tmp/$n.txt" | grep -v "^$"
      [[ $(<"/tmp/$n.salida") == 0 ]] && grep -q "^test result: ok" "/tmp/$n.txt" || { echo "✘ $n no terminó bien: salida $(<"/tmp/$n.salida")"; fallo=1; }
    done; exit $fallo' |
  tee .cache/registro/exe-salida

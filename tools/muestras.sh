#!/usr/bin/env bash
# Vuelve a generar los PDF de prueba en muestras/ y el icono en arte/.
set -euo pipefail
cd "$(dirname "$0")/.."
docker build -q --target muestras -t pidi-muestras tools >/dev/null
mkdir -p muestras
docker run --rm --network none --user "$(id -u):$(id -g)" -v "$PWD:/src" -w /src pidi-muestras \
  python3 tools/muestras.py muestras
(cd muestras && sha256sum ./*.pdf >HUELLAS.txt)
ls -l muestras

#!/usr/bin/env bash
# Vuelve a generar muestras/firmas/, con certificados nuevos.
set -euo pipefail
cd "$(dirname "$0")/.."
docker build -q --target firmas -t pidi-firmas tools >/dev/null
docker run --rm --network none --user "$(id -u):$(id -g)" -v "$PWD:/src" -w /src pidi-firmas \
  /venv/bin/python tools/firmas.py muestras/firmas
(cd muestras/firmas && sha256sum ./* >../HUELLAS-firmas.txt)
ls -l muestras/firmas

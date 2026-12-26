#!/usr/bin/env bash
# Corre una orden dentro del entorno de compilación: tools/en-docker.sh cargo test -p pidi-nucleo
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p .cache/cargo
exec docker run --rm --init --memory=3g --memory-swap=3g --oom-score-adj=1000 --cpus=4 --user "$(id -u):$(id -g)" \
  -v "$PWD:/src" -v "$PWD/.cache:/cache" pidi-compilar "$@"

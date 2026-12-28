#!/usr/bin/env bash
# Compila Pidi para Windows y deja en dist/ la versión portable y el instalador, que lleva también el complemento de
# firma. Con --pruebas, corre además las pruebas, el formato y clippy, cada uno en su contenedor y de a dos como mucho.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. tools/turnos.sh
tools/pdfium.sh || exit 1
docker build -q --target compilar -t pidi-compilar tools >/dev/null || exit 1
mkdir -p .cache/cargo .cache/registro dist
W=x86_64-pc-windows-gnu
declare -A tareas
lanzar() {
  local nombre=$1; shift
  turno 2 2500
  docker run --rm --init --memory=2500m --memory-swap=2500m "${CUIDADO[@]}" --cpus="$(nucleos 3)" --user "$(id -u):$(id -g)" \
    -v "$PWD:/src" -v "$PWD/.cache:/cache" pidi-compilar "$@" >".cache/registro/$nombre" 2>&1 &
  tareas[$nombre]=$!
}
lanzar compilar cargo build --release --locked --target $W -p pidi -p medidor
if [[ "${1:-}" == --pruebas ]]; then
  lanzar pruebas cargo test --locked -p pidi-nucleo -p medidor
  lanzar clippy cargo clippy --locked --target $W --workspace --all-targets -- -D warnings
  lanzar formato cargo fmt --all --check
  # El núcleo también tiene que valer para macOS. Sin el SDK de Apple, solo se comprueban los tipos.
  lanzar macos cargo check --locked --target aarch64-apple-darwin -p pidi-nucleo
fi
fallo=0
for nombre in "${!tareas[@]}"; do
  if wait "${tareas[$nombre]}"; then echo "✔ $nombre"
  else echo "✘ $nombre"; tail -n "${LINEAS:-60}" ".cache/registro/$nombre"; fallo=1; fi
done
[[ $fallo == 0 ]] || exit 1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tools/en-docker.sh python3 tools/empaquetar.py "$version" "target/$W/release" || exit 1
tools/compilar-firma.sh || exit 1
rm -f dist/Instalar-Pidi-*.exe # solo queda la versión actual
tools/en-docker.sh makensis -V2 -WX -DVERSION="$version" instalador/pidi.nsi || exit 1
ls -l dist/*.exe dist/*.zip

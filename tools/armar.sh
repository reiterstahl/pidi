#!/usr/bin/env bash
# Arma en dist/ lo que se entrega, con lo que ya está compilado.
#   sin nada      con los programas sin firmar. Deja en dist/por-firmar los que llevan firma digital.
#   <carpeta>     con los de esa carpeta, ya firmados.
set -euo pipefail
cd "$(dirname "$0")/.."
. tools/turnos.sh
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -f dist/Instalar-Pidi-*.exe # solo queda la versión actual
instalador() {
  # NSIS guarda la hora de lo que mete: sin esto, el mismo commit da instaladores distintos.
  touch -d "@$SOURCE_DATE_EPOCH" dist/firma/* arte/instalador.bmp
  tools/en-docker.sh makensis -V2 -WX -DVERSION="$version" "$@" instalador/pidi.nsi
}
if (($#)); then
  firmados=$(realpath --relative-to=. "$1")
  for a in pidi medidor pidi-firma Desinstalar; do [[ -s $firmados/$a.exe ]] || { echo "Falta $a.exe"; exit 1; }; done
  tools/en-docker.sh python3 tools/empaquetar.py "$version" "$firmados"
  cp "$firmados/pidi-firma.exe" dist/firma/
  instalador -DDESINSTALADOR="/src/$firmados/Desinstalar.exe"
else
  rm -rf dist/por-firmar; mkdir -p dist/por-firmar
  instalador -DSACAR_DESINSTALADOR=/src/dist/por-firmar/Desinstalar.exe
  cp "dist/Pidi-$version"/{pidi,medidor}.exe dist/firma/pidi-firma.exe dist/por-firmar/
fi
revisar=("dist/Pidi-$version"/{pidi,medidor}.exe "dist/Pidi-$version/pdfium.dll" dist/firma/pidi-firma.exe dist/Instalar-Pidi-"$version".exe)
[[ ! -s dist/por-firmar/Desinstalar.exe ]] || revisar+=(dist/por-firmar/Desinstalar.exe)
tools/en-docker.sh python3 tools/identidad.py "$version" "${revisar[@]}"
ls -l dist/*.exe dist/*.zip

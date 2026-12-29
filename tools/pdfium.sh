#!/usr/bin/env bash
# Baja PDFium a terceros/pdfium/<plataforma>, siempre la misma versión y con la huella comprobada.
# Uso: tools/pdfium.sh [win-x64] [linux-x64] [mac-univ] [android-arm64] [android-x64]
#   (sin nada: las dos primeras)
#
# Son los binarios sin V8 ni XFA: el JavaScript de un PDF no tiene con qué ejecutarse.
# También corre en macOS, que trae un bash viejo y no siempre sha256sum, y en Windows, que no tiene shasum.
set -euo pipefail
cd "$(dirname "$0")/.."
sumas() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
VERSION=8230
(($#)) || set -- win-x64 linux-x64
for p in "$@"; do
  case $p in
    win-x64) huella=87e9e231c61305fb571cd18e2fa19f9d95a2f3604bd2214a82153da9bfaebdfa ;;
    linux-x64) huella=c6574db9540041abed514ec5ab51a764a281b9c36bee764b81397ac39ead63a8 ;;
    mac-univ) huella=e22a14f8bc8e4f735d1884f003d080da5bb61a1af7d23b6a899f9951a6a8dec0 ;;
    android-arm64) huella=ed3c3ea004f2ebba30b1f9f3866a6fdf16895cf2be135a7d276441e10d07cae8 ;;
    android-x64) huella=922abf8b534ad141235f4b8ae42281782b48d7d9d17fc6f91bd290949bc4f1a1 ;;
    *) echo "plataforma desconocida: $p" >&2; exit 1 ;;
  esac
  destino=terceros/pdfium/$p
  [[ -f $destino/.huella && $(<"$destino/.huella") == "$huella" ]] && continue
  tgz=$(mktemp)
  curl -sfL -m 300 -o "$tgz" \
    "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$VERSION/pdfium-$p.tgz"
  echo "$huella  $tgz" | sumas -c - >/dev/null || { echo "la huella de PDFium para $p no coincide" >&2; exit 1; }
  rm -rf "$destino"; mkdir -p "$destino"
  tar xzf "$tgz" -C "$destino"; rm -f "$tgz"
  echo "$huella" >"$destino/.huella"
  echo "PDFium $VERSION para $p"
done

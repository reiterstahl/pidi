#!/usr/bin/env bash
# Baja PDFium a terceros/pdfium/<plataforma>, siempre la misma versión y con la huella comprobada.
# Uso: tools/pdfium.sh [win-x64] [linux-x64] [mac-arm64]   (sin nada: las dos primeras)
#
# Son los binarios sin V8 ni XFA: el JavaScript de un PDF no tiene con qué ejecutarse.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=8230
declare -A HUELLAS=(
  [win-x64]=87e9e231c61305fb571cd18e2fa19f9d95a2f3604bd2214a82153da9bfaebdfa
  [linux-x64]=c6574db9540041abed514ec5ab51a764a281b9c36bee764b81397ac39ead63a8
  [mac-arm64]=ff40366e606f1e8fc60a1bc263794f386ec6ce0c891f714d87f2e7c38e324110
)
(($#)) || set -- win-x64 linux-x64
for p in "$@"; do
  huella=${HUELLAS[$p]:?plataforma desconocida: $p}
  destino=terceros/pdfium/$p
  [[ -f $destino/.huella && $(<"$destino/.huella") == "$huella" ]] && continue
  tgz=$(mktemp)
  curl -sfL -m 300 -o "$tgz" \
    "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$VERSION/pdfium-$p.tgz"
  echo "$huella  $tgz" | sha256sum -c --quiet
  rm -rf "$destino"; mkdir -p "$destino"
  tar xzf "$tgz" -C "$destino"; rm -f "$tgz"
  echo "$huella" >"$destino/.huella"
  echo "PDFium $VERSION para $p"
done

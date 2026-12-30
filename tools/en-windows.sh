#!/usr/bin/env bash
# Corre tools/probar-windows.ps1 en el escritorio de un Windows por SSH y trae los resultados.
# Hace falta la sesión iniciada y desbloqueada, y que nadie use el equipo mientras tanto.
# Uso: tools/en-windows.sh [equipo] [opciones del medidor]   Ejemplo: en-windows.sh pidi-windows "--detalle"
set -euo pipefail
cd "$(dirname "$0")/.."
equipo=${1:-pidi-windows}; medidor=${2:-}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
destino=$PWD/.cache/windows; mkdir -p "$destino"
scp -qr tools/probar-windows.ps1 tools/probar-ayudas.ps1 tools/lanzar-en-escritorio.ps1 muestras/firmas "$equipo:C:/pidi-pruebas/"
ssh -q "$equipo" "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\pidi-pruebas\\lanzar-en-escritorio.ps1 -Version $version ${medidor:+-Medidor \"$medidor\"}"
scp -q "$equipo:C:/pidi-pruebas/salida/*.*" "$destino/"
[[ -z $medidor ]] || scp -qr "$equipo:C:/pidi-pruebas/Pidi-$version/resultados" "$destino/"
cat "$destino/registro.txt"

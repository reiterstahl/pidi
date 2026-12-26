#!/usr/bin/env bash
# Corre tools/probar-windows.ps1 en el escritorio de un Windows por SSH y trae los resultados.
# Hace falta la sesión iniciada y desbloqueada, y que nadie use el equipo mientras tanto.
# Uso: tools/en-windows.sh [equipo] [opciones del medidor]   Ejemplo: en-windows.sh pidi-windows "--detalle"
set -euo pipefail
cd "$(dirname "$0")/.."
equipo=${1:-pidi-windows}; medidor=${2:-}
destino=$PWD/.cache/windows; mkdir -p "$destino"
scp -q tools/probar-windows.ps1 tools/lanzar-en-escritorio.ps1 "$equipo:C:/pidi-pruebas/"
ssh -q "$equipo" "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\pidi-pruebas\\lanzar-en-escritorio.ps1 ${medidor:+-Medidor \"$medidor\"}"
scp -q "$equipo:C:/pidi-pruebas/salida/*.*" "$destino/"
[[ -z $medidor ]] || scp -qr "$equipo:C:/pidi-pruebas/Pidi-0.1.0/resultados" "$destino/"
cat "$destino/registro.txt"

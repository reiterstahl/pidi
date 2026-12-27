#!/usr/bin/env bash
# Compila el complemento de firma. Usa lo que deja compilar.sh, que lo llama antes de armar el instalador.
#   --pruebas   el que acepta una tarjeta y una autoridad de mentira, en .cache/firma-pruebas. Nunca se entrega.
#   sin nada    el de verdad, en dist/firma, para el instalador, y dist/Pidi-x-eSign-<versión>.zip con Pidi y el complemento juntos.
set -euo pipefail
cd "$(dirname "$0")/.."
W=x86_64-pc-windows-gnu; hecho=target/$W/release
en() { tools/en-docker.sh bash -c 'cd complementos && "$@"' _ "$@"; }
if [[ "${1:-}" == --pruebas ]]; then
  en cargo fmt --all --check
  en cargo clippy --locked --target $W --workspace --all-targets --features pidi-firma/pruebas -- -D warnings
  en cargo build --locked --release --target $W --features pidi-firma/pruebas
  mkdir -p .cache/firma-pruebas; cp $hecho/{pidi-firma.exe,tarjeta_falsa.dll} .cache/firma-pruebas/
  exit
fi
en cargo build --locked --release --target $W -p pidi-firma
# Por las dudas: el que se entrega solo habla con los servicios oficiales.
if grep -aq PIDI_PRUEBA_ $hecho/pidi-firma.exe; then echo "Es el de las pruebas"; exit 1; fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p dist/firma; cp $hecho/pidi-firma.exe dist/firma/
tools/en-docker.sh python3 tools/licencias-firma.py dist/firma/LICENCIAS.txt
python3 - "$version" <<'P'
import sys, zipfile
from pathlib import Path
v = sys.argv[1]
base, zip_ = Path(f"dist/Pidi-{v}"), Path(f"dist/Pidi-x-eSign-{v}.zip")
with zipfile.ZipFile(zip_, "w", zipfile.ZIP_DEFLATED) as z:
    for a in [base / "pidi.exe", base / "pdfium.dll", *sorted((base / "licencias").rglob("*"))]:
        if a.is_file():
            z.write(a, f"Pidi-x-eSign/{a.relative_to(base)}")
    for a in sorted(Path("dist/firma").iterdir()):
        z.write(a, f"Pidi-x-eSign/firma/{a.name}")
print(f"{zip_}: {zip_.stat().st_size / 1e6:.1f} MB")
P

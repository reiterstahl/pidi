"""Arma dist/Pidi-<versión>/ y su zip: el programa, PDFium, el medidor, los PDF de prueba y las licencias.

El instalador lleva las licencias juntas, en dist/LICENCIAS.txt.
"""

import os
import shutil
import sys
import zipfile
from pathlib import Path

from licencias import reunir

version, compilado = sys.argv[1], Path(sys.argv[2])
pdfium = Path("terceros/pdfium/win-x64")
carpeta = Path(f"dist/Pidi-{version}")
muestras = ["factura", "enlaces", "marcadores", "factura-sin-fuentes", "escaneo", "informe", "largo", "tamanos",
            "formulario", "protegido", "sin-permisos", "danado"]

# Los archivos se reescriben. Lo que ya no corresponde no entra al zip, que se arma con esta lista.
copias = [
    (compilado / "pidi.exe", "pidi.exe"),
    (compilado / "medidor.exe", "medidor.exe"),
    (pdfium / "bin/pdfium.dll", "pdfium.dll"),
    (Path("docs/LEEME.txt"), "LEEME.txt"),
    (Path("LICENSE"), "licencias/PIDI.txt"),
    (pdfium / "LICENSE", "licencias/PDFIUM-BINARIOS.txt"),
    *((a, f"licencias/pdfium/{a.name}") for a in sorted((pdfium / "licenses").iterdir())),
    *((Path(f"muestras/{m}.pdf"), f"muestras/{m}.pdf") for m in muestras),
]
for origen, destino in copias:
    (carpeta / destino).parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(origen, carpeta / destino)
# Las bibliotecas de Rust que van dentro de los .exe.
(carpeta / "licencias/RUST.txt").write_text(reunir(".", ["pidi", "medidor"]), "utf-8")

licencias = sorted(d for _, d in copias if d.startswith("licencias/")) + ["licencias/RUST.txt"]
Path("dist/LICENCIAS.txt").write_text("\n\n".join(
    f"{'#' * 80}\n{Path(d).relative_to('licencias')}\n{'#' * 80}\n\n{(carpeta / d).read_text('utf-8', 'replace')}"
    for d in licencias), "utf-8-sig", newline="\r\n")

# Con la fecha del último cambio, y no la de hoy, el mismo código da el mismo zip y el mismo instalador.
if fecha := int(os.environ.get("SOURCE_DATE_EPOCH", 0)):
    for a in [*(carpeta / d for _, d in copias), carpeta / "licencias/RUST.txt", Path("dist/LICENCIAS.txt")]:
        os.utime(a, (fecha, fecha))

archivo = Path(f"dist/Pidi-portable-{version}.zip")
with zipfile.ZipFile(archivo, "w", zipfile.ZIP_DEFLATED) as z:
    for destino in sorted([d for _, d in copias] + ["licencias/RUST.txt"]):
        z.write(carpeta / destino, f"Pidi-{version}/{destino}")
print(f"{archivo}: {archivo.stat().st_size / 1e6:.1f} MB")

"""Falla si a un programa le falta decir qué es, de quién o qué versión trae. Sin esos datos, el modelo automático de
Microsoft Defender puede tomarlo por un troyano.

Uso: identidad.py <versión> <programa>...
"""

import struct
import sys
from pathlib import Path

DATOS = ("CompanyName", "FileDescription", "LegalCopyright", "ProductName", "OriginalFilename", "FileVersion", "ProductVersion")
AJENOS = {"pdfium.dll"}  # Lleva los de sus autores.
NUESTROS = {"CompanyName": "Reiterstahl", "ProductName": "Pidi",
            "LegalCopyright": "Copyright © 2026 Rolando QR. Licencia GNU GPL 3.0."}


def leer(programa):
    """Los textos del recurso VERSIONINFO. El primero es el del programa: un instalador lleva otros adentro."""
    crudo = programa.read_bytes()
    marca = crudo.find("VS_VERSION_INFO\0".encode("utf-16le"))
    if marca < 0:
        return {}
    bloque = crudo[marca - 6:marca - 6 + struct.unpack_from("<H", crudo, marca - 6)[0]]
    datos = {}
    for d in DATOS:
        nombre = f"{d}\0".encode("utf-16le")
        lugar = bloque.find(nombre)
        if lugar >= 0:
            # Cada texto empieza en un múltiplo de cuatro, contado desde el principio del recurso.
            desde = (lugar + len(nombre) + 3) & ~3
            letras = struct.unpack_from("<H", bloque, lugar - 4)[0]
            datos[d] = bloque[desde:desde + letras * 2].decode("utf-16le").rstrip("\0").strip()
    return datos


version, programas = sys.argv[1], [Path(a) for a in sys.argv[2:]]
fallas = []
for p in programas:
    datos = leer(p)
    fallas += [f"{p.name}: falta {d}" for d in DATOS if not datos.get(d)]
    if p.name not in AJENOS:
        esperado = NUESTROS | {"FileVersion": version, "ProductVersion": version}
        fallas += [f"{p.name}: {d} dice «{datos[d]}»" for d, v in esperado.items() if datos.get(d) and datos[d] != v]
if fallas:
    sys.exit("Programas sin identidad completa:\n" + "\n".join(fallas))
print(f"identidad completa en {len(programas)} programas")

"""Revisa con pyHanko, que no comparte nada con el motor, los PDF que firmaron las pruebas.

    validar-firmados.py <carpeta de la autoridad> <carpeta con los PDF>
"""

import sys
from pathlib import Path

from pyhanko.keys import load_cert_from_pemder
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign.validation import validate_pdf_signature, validate_pdf_timestamp
from pyhanko.sign.validation.dss import DocumentSecurityStore

contexto = {"trust_roots": [load_cert_from_pemder(str(Path(sys.argv[1]) / "raiz.cer"))], "revocation_mode": "require"}
firmados = sorted(Path(sys.argv[2]).glob("*-firmado*.pdf"))
for ruta in firmados:
    with ruta.open("rb") as f:
        lector = PdfFileReader(f)
        if lector.encrypted:  # la de muestras/protegido.pdf
            assert lector.decrypt("pidi").status.name != "FAILED", f"{ruta.name}: cambió la contraseña"
        # Solo con lo que trae el archivo, como dentro de diez años.
        reglas = lambda: DocumentSecurityStore.read_dss(lector).as_validation_context(contexto)
        # Una de las muestras ya traía la firma de otra autoridad: acá interesan las de la tarjeta.
        firmas = [s for s in lector.embedded_regular_signatures
                  if "ANDREA" in s.signer_cert.subject.native["common_name"]]
        assert firmas, f"{ruta.name}: no la firmó la tarjeta"
        for s in firmas:
            e = validate_pdf_signature(s, reglas())
            assert e.bottom_line and e.timestamp_validity.trusted, f"{ruta.name}: {e.pretty_print_details()}"
        sello = lector.embedded_timestamp_signatures[-1]
        e = validate_pdf_timestamp(sello, reglas())
        assert e.intact and e.valid and e.trusted, f"{ruta.name}: el sello del archivo"
        assert sello.coverage.name.startswith("ENTIRE"), f"{ruta.name}: {sello.coverage}"
        print("✔", ruta.name, f"{len(firmas)} con la tarjeta")
assert firmados, "no hay nada firmado"

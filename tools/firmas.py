"""Genera los PDF firmados de prueba. Corre en la imagen pidi-firmas: tools/firmas.sh

Los certificados son inventados y sus claves no se guardan: cada corrida hace un juego nuevo, y hay
que versionar todo junto. `raiz.cer` es la autoridad que las pruebas aceptan como confiable.
"""

import hashlib
import io
import re
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path

from asn1crypto import crl as acrl, keys, x509 as ax509
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, rsa
from cryptography.x509.oid import AuthorityInformationAccessOID, ExtendedKeyUsageOID as Uso, NameOID
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils import generic
from pyhanko.sign import fields, signers
from pyhanko.sign.timestamps import DummyTimeStamper
from pyhanko.sign.validation.dss import DocumentSecurityStore
from pyhanko_certvalidator.registry import SimpleCertificateStore
from reportlab import rl_config
from reportlab.lib.pagesizes import A4
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen.canvas import Canvas

# Los certificados dicen que sus listas de anulados están acá: nunca sale de la computadora.
EMISOR = "http://127.0.0.1:47611"
salida = Path(sys.argv[1])
salida.mkdir(parents=True, exist_ok=True)
rl_config.invariant = 1
FUENTES = Path("/usr/share/fonts/truetype/dejavu")
pdfmetrics.registerFont(TTFont("Texto", FUENTES / "DejaVuSans.ttf"))
pdfmetrics.registerFont(TTFont("Negrita", FUENTES / "DejaVuSans-Bold.ttf"))
utc = lambda *a: datetime(*a, tzinfo=timezone.utc)


def emitir(nombre, emisor=None, archivo=None, donde=EMISOR, curva=False, usos=(Uso.EMAIL_PROTECTION,), autoridad=False,
           desde=utc(2020, 1, 1), hasta=utc(2099, 1, 1), critico=False):
    clave = ec.generate_private_key(ec.SECP256R1()) if curva else rsa.generate_private_key(65537, 2048)
    sujeto = x509.Name([x509.NameAttribute(NameOID.ORGANIZATION_NAME, "Pruebas de Pidi"),
                        x509.NameAttribute(NameOID.COMMON_NAME, nombre)])
    firmante = emisor or (None, clave, sujeto, None)
    c = (x509.CertificateBuilder().subject_name(sujeto).issuer_name(firmante[2])
         .public_key(clave.public_key()).serial_number(x509.random_serial_number())
         .not_valid_before(desde).not_valid_after(hasta)
         .add_extension(x509.BasicConstraints(autoridad, None), True)
         .add_extension(x509.SubjectKeyIdentifier.from_public_key(clave.public_key()), False)
         .add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(firmante[1].public_key()), False)
         .add_extension(x509.KeyUsage(not autoridad, not autoridad, False, False, False, autoridad,
                                      autoridad, False, False), True))
    if emisor:
        lugar = lambda tipo: x509.UniformResourceIdentifier(f"{donde}/{firmante[3]}.{tipo}")
        c = c.add_extension(x509.CRLDistributionPoints(
            [x509.DistributionPoint([lugar("crl")], None, None, None)]), False)
        c = c.add_extension(x509.AuthorityInformationAccess(
            [x509.AccessDescription(AuthorityInformationAccessOID.CA_ISSUERS, lugar("cer"))]), False)
    if usos and not autoridad:
        c = c.add_extension(x509.ExtendedKeyUsage(usos), critico)
    return c.sign(firmante[1], hashes.SHA256()), clave, sujeto, archivo


def anulados(emisor, casos=()):
    c = (x509.CertificateRevocationListBuilder().issuer_name(emisor[2])
         .last_update(utc(2020, 1, 1)).next_update(utc(2099, 1, 1))
         .add_extension(x509.CRLNumber(1), False)
         .add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(emisor[1].public_key()), False))
    for cert, cuando in casos:
        c = c.add_revoked_certificate(x509.RevokedCertificateBuilder().serial_number(
            cert[0].serial_number).revocation_date(cuando).build())
    (salida / f"{emisor[3]}.crl").write_bytes(
        c.sign(emisor[1], hashes.SHA256()).public_bytes(serialization.Encoding.DER))


def der(c):
    return c[0].public_bytes(serialization.Encoding.DER)


def asn1(c):
    clave = c[1].private_bytes(serialization.Encoding.DER, serialization.PrivateFormat.PKCS8,
                               serialization.NoEncryption())
    return ax509.Certificate.load(der(c)), keys.PrivateKeyInfo.load(clave)


def contrato():
    b = io.BytesIO()
    c = Canvas(b, pagesize=A4, pageCompression=0)
    c.setTitle("Contrato de prueba")
    c.setFont("Negrita", 22)
    c.drawString(60, 760, "CONTRATO DE PRUEBA")
    c.setFont("Texto", 11)
    for i, t in enumerate(("Documento ficticio para probar las firmas en Pidi.",
                           "Las personas y los certificados son inventados.",
                           "El precio acordado es de 1 000,00.")):
        c.drawString(60, 720 - 20 * i, t)
    c.save()
    return b.getvalue()


def firmar(pdf, c, cadena, campo="Firma1", sello=None, lugar=60):
    cert, clave = asn1(c)
    otros = SimpleCertificateStore()
    otros.register_multiple([asn1(x)[0] for x in cadena])
    s = signers.SimpleSigner(signing_cert=cert, signing_key=clave, cert_registry=otros)
    w = IncrementalPdfFileWriter(io.BytesIO(pdf))
    meta = signers.PdfSignatureMetadata(field_name=campo, md_algorithm="sha256")
    donde = fields.SigFieldSpec(campo, on_page=0, box=(lugar, 560, lugar + 200, 620))
    p = signers.PdfSigner(meta, s, timestamper=sello, new_field_spec=donde)
    return p.sign_pdf(w).getvalue()


raiz = emitir("Autoridad de prueba de Pidi", archivo="raiz", autoridad=True)
media = emitir("Emisor de prueba de Pidi", raiz, "emisor", autoridad=True)
otra = emitir("Autoridad desconocida", archivo="otra", autoridad=True)
ana, luis = emitir("Ana Ejemplo", media), emitir("Luis Muestra", media, curva=True)
nora = emitir("Nora Anulada", media)
sola = emitir("Ana Ejemplo", media, donde="http://127.0.0.1:47612")  # ahí no contesta nadie
eva = emitir("Eva Vencida", media, hasta=utc(2022, 1, 1))
sitio = emitir("www.ejemplo.test", media, usos=(Uso.SERVER_AUTH, Uso.CLIENT_AUTH))
ajena = emitir("Ana Ejemplo", otra)
reloj = emitir("Sellos de prueba", media, usos=(Uso.TIME_STAMPING,), critico=True)
buenos = [media, raiz]
# Lo que se ve donde faltan los certificados de Costa Rica, y alguien que se hace pasar por ellos.
imitada = emitir("CA RAIZ NACIONAL - COSTA RICA v2", archivo="otra-raiz", autoridad=True)
sinpe = emitir("CA SINPE - PERSONA FISICA v2", imitada, "otra-sinpe", autoridad=True)
tica = emitir("Ana Ejemplo", sinpe)
anulados(raiz)
anulados(media, [(nora, utc(2025, 1, 1))])
anulados(otra)


def sello(cuando):
    cert, clave = asn1(reloj)
    otros = SimpleCertificateStore()
    otros.register_multiple([asn1(x)[0] for x in buenos])
    return DummyTimeStamper(cert, clave, certs_to_embed=otros, fixed_dt=cuando)


base = contrato()
valida = firmar(base, ana, buenos)
listos = {
    "valida": valida,
    "dos-firmas": firmar(valida, luis, buenos, campo="Firma2", lugar=300),
    "sin-respuesta": firmar(base, sola, buenos),
    "desconocida": firmar(base, ajena, []),  # sin su autoridad: tienta a ir a buscarla
    "falta-costa-rica": firmar(base, tica, []),
    "imita-costa-rica": firmar(base, tica, [sinpe, imitada]),
    "sitio-web": firmar(base, sitio, buenos),
    "vencida": firmar(base, eva, buenos),
    "vencida-con-sello": firmar(base, eva, buenos, sello=sello(utc(2021, 6, 1))),
    "vencida-sello-tardio": firmar(base, eva, buenos, sello=sello(utc(2024, 6, 1))),
    "anulada": firmar(base, nora, buenos),
    "anulada-con-sello": firmar(base, nora, buenos, sello=sello(utc(2024, 6, 1))),
    "anulada-sello-tardio": firmar(base, nora, buenos, sello=sello(utc(2025, 6, 1))),
}
# Un cambio de un byte dentro de lo firmado, sin tocar la estructura: el tamaño de una letra.
i = valida.index(b" 22 Tf")
listos["alterada"] = valida[:i] + b" 23 Tf" + valida[i + 6:]
# Lo mismo, y además con el resumen corregido para que coincida: solo la clave de Ana lo delata.
def resumen(pdf):
    a, b, c, d = map(int, re.search(rb"/ByteRange\s*\[([^]]*)\]", pdf)[1].split())
    return hashlib.sha256(pdf[a:a + b] + pdf[c:c + d]).hexdigest().encode()


viejo = re.compile(resumen(valida), re.I)
assert len(viejo.findall(valida)) == 1
listos["falsificada"] = viejo.sub(resumen(listos["alterada"]), listos["alterada"])
# Un dato agregado al final, como lo haría cualquier editor. La firma sigue valiendo.
w = IncrementalPdfFileWriter(io.BytesIO(valida))
w.root["/Agregado"] = generic.pdf_string("después de firmar")
w.update_root()
b = io.BytesIO()
w.write(b)
listos["agregada"] = b.getvalue()
# Lo mismo, tapado con un sello de tiempo, que cualquiera puede pedir.
w = IncrementalPdfFileWriter(io.BytesIO(listos["agregada"]))
listos["agregada-con-sello"] = signers.PdfTimeStamper(sello(utc(2026, 1, 1))).timestamp_pdf(
    w, "sha256").getvalue()

# Una firma de largo plazo: detrás lleva los certificados, las listas de anulados y un sello de
# tiempo. El emisor y la autoridad solo están ahí, no en la firma.
larga = firmar(base, ana, [], sello=sello(utc(2026, 1, 1)))
w = IncrementalPdfFileWriter(io.BytesIO(larga))
DocumentSecurityStore.supply_dss_in_writer(
    w, w.prev.embedded_signatures[0].pkcs7_content.hex().upper().encode(),
    certs=[asn1(x)[0] for x in (raiz, media, ana, reloj)],
    crls=[acrl.CertificateList.load((salida / f"{n}.crl").read_bytes()) for n in ("raiz", "emisor")])
w.write_in_place()
w = IncrementalPdfFileWriter(io.BytesIO(w.prev.stream.getvalue()))
listos["largo-plazo"] = signers.PdfTimeStamper(sello(utc(2026, 1, 1))).timestamp_pdf(w, "sha256").getvalue()

for nombre, datos in listos.items():
    (salida / f"{nombre}.pdf").write_bytes(datos)
(salida / "raiz.cer").write_bytes(der(raiz))

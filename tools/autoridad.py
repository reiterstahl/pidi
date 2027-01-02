"""Una autoridad de mentira para probar la firma con tarjeta. Corre en la imagen pidi-firmas.

    autoridad.py <carpeta> [-- programa y argumentos]

Deja en la carpeta `raiz.pem`, `raiz.cer` y `tarjeta/`, que lee la tarjeta falsa, y atiende en este puerto las
consultas que haría la firma: certificados, listas de anulados, estado y sello de tiempo. Con un programa, lo corre
y termina con él; si no, atiende hasta que la paren. Lo que haya en `<carpeta>/modo` cambia sus respuestas:
`revocado`, `sin sello` o `lento`.

También hace de Agente GAUDI: firma las copias que aparecen en `<carpeta>/gaudi/firma-*`, como si alguien las aprobara en
su teléfono. Con el modo `gaudi espera` no contesta; con `gaudi al lado` deja la firmada con otro nombre; con `gaudi vecina`
aprueba otra persona, con `gaudi otro nombre` el certificado trae otro apellido, y con `gaudi cambia` la copia vuelve con algo más.
"""

import os
import subprocess
import sys
import time
from datetime import datetime, timedelta, timezone
from io import BytesIO
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
from urllib.parse import unquote

from asn1crypto import crl as acrl, keys, ocsp as aocsp, tsp, x509 as ax509
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization as ser
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.x509 import ocsp
from cryptography.x509.oid import AuthorityInformationAccessOID as Acceso, ExtendedKeyUsageOID as Uso, NameOID
from pyhanko.pdf_utils import generic as g
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.sign import signers
from pyhanko.sign.fields import SigSeedSubFilter
from pyhanko.sign.signers.pdf_signer import PdfTimeStamper
from pyhanko.sign.timestamps.dummy_client import DummyTimeStamper
from pyhanko.sign.validation.dss import DocumentSecurityStore
from pyhanko_certvalidator.registry import SimpleCertificateStore

PUERTO = 47612
BASE = f"http://127.0.0.1:{PUERTO}"
AHORA = datetime.now(timezone.utc)
carpeta = Path(sys.argv[1])
(carpeta / "tarjeta").mkdir(parents=True, exist_ok=True)


class Certificado:
    def __init__(self, nombre, emisor=None, ca=False, uso=None, persona=None):
        self.clave, self.nombre = rsa.generate_private_key(65537, 2048), nombre
        emisor = emisor or self
        sujeto = [x509.NameAttribute(NameOID.COMMON_NAME, nombre)]
        if persona:
            sujeto.append(x509.NameAttribute(NameOID.SERIAL_NUMBER, persona))
        self.sujeto = x509.Name(sujeto)
        c = (x509.CertificateBuilder().subject_name(self.sujeto).issuer_name(emisor.sujeto)
             .public_key(self.clave.public_key()).serial_number(x509.random_serial_number())
             .not_valid_before(AHORA - timedelta(days=1)).not_valid_after(AHORA + timedelta(days=365))
             .add_extension(x509.BasicConstraints(ca, None), True)
             .add_extension(x509.SubjectKeyIdentifier.from_public_key(self.clave.public_key()), False)
             .add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(emisor.clave.public_key()), False)
             .add_extension(x509.KeyUsage(not ca, bool(persona), False, False, False, ca, ca, False, False), True))
        if emisor is not self:
            # Como en las direcciones del BCCR, el nombre lleva espacios sin codificar.
            lugar = lambda que: x509.UniformResourceIdentifier(f"{BASE}/{que}")
            accesos = [x509.AccessDescription(Acceso.CA_ISSUERS, lugar(f"{emisor.nombre}.crt"))]
            if persona:
                accesos.append(x509.AccessDescription(Acceso.OCSP, lugar("ocsp")))
            c = (c.add_extension(x509.AuthorityInformationAccess(accesos), False)
                 .add_extension(x509.CRLDistributionPoints(
                     [x509.DistributionPoint([lugar(f"{emisor.nombre}.crl")], None, None, None)]), False))
        if uso:
            c = c.add_extension(x509.ExtendedKeyUsage([uso]), uso == Uso.TIME_STAMPING)
        if uso == Uso.OCSP_SIGNING:
            c = c.add_extension(x509.OCSPNoCheck(), False)
        self.cert = c.sign(emisor.clave, hashes.SHA512() if ca else hashes.SHA256())
        self.der = self.cert.public_bytes(ser.Encoding.DER)

    def anulados(self):
        c = (x509.CertificateRevocationListBuilder().issuer_name(self.sujeto).last_update(AHORA - timedelta(hours=1))
             .next_update(AHORA + timedelta(days=5)).add_extension(x509.CRLNumber(7), False)
             .add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(self.clave.public_key()), False))
        return c.sign(self.clave, hashes.SHA256()).public_bytes(ser.Encoding.DER)

    def clave_der(self):
        return self.clave.private_bytes(ser.Encoding.DER, ser.PrivateFormat.PKCS8, ser.NoEncryption())


raiz = Certificado("CA RAIZ DE PRUEBA", ca=True)
politica = Certificado("CA POLITICA DE PRUEBA", raiz, ca=True)
emisora = Certificado("CA EMISORA DE PRUEBA", politica, ca=True)
estado = Certificado("OCSP DE PRUEBA", emisora, uso=Uso.OCSP_SIGNING)
tsa = Certificado("TSA DE PRUEBA", politica, uso=Uso.TIME_STAMPING)
persona = Certificado("ANDREA MUÑOZ VEGA (FIRMA)", emisora, persona="CPF-01-0123-0456")
casada = Certificado("ANDREA MUÑOZ SOLÍS (FIRMA)", emisora, persona="CPF-01-0123-0456")
vecina = Certificado("LUIS MORA SOTO (FIRMA)", emisora, persona="CPF-01-0999-0888")
otra = Certificado("ANDREA MUÑOZ VEGA (AUTENTICACION)", emisora)

registro = SimpleCertificateStore()
registro.register(ax509.Certificate.load(politica.der))
sellador = DummyTimeStamper(tsa_cert=ax509.Certificate.load(tsa.der), certs_to_embed=registro,
                            tsa_key=keys.PrivateKeyInfo.load(tsa.clave_der()))
(carpeta / "raiz.pem").write_bytes(raiz.cert.public_bytes(ser.Encoding.PEM))
(carpeta / "raiz.cer").write_bytes(raiz.der)
(carpeta / "tarjeta/firma.key").write_bytes(persona.clave_der())
(carpeta / "tarjeta/firma.crt").write_bytes(persona.der)
(carpeta / "tarjeta/vecina.crt").write_bytes(vecina.der)
(carpeta / "tarjeta/otra.crt").write_bytes(otra.der)


def leer_modo():
    modo = carpeta / "modo"
    for _ in range(40):
        try:
            return modo.read_text().strip() if modo.exists() else ""
        except OSError:  # la prueba lo está escribiendo, y Windows no deja leerlo mientras tanto
            time.sleep(0.05)
    return modo.read_text().strip()


def responder(ruta, cuerpo):
    modo = leer_modo()
    if ruta == "/tsa" and modo != "sin sello":
        if modo == "lento":
            time.sleep(4)
        return sellador.request_tsa_response(tsp.TimeStampReq.load(cuerpo)).dump()
    if ruta == "/ocsp":
        return estado_de(persona, modo == "revocado")
    for a in (raiz, politica, emisora):
        if ruta == f"/{a.nombre}.crt":
            return a.der
        if ruta == f"/{a.nombre}.crl":
            return a.anulados()
    return None


def estado_de(quien, malo=False):
    return (ocsp.OCSPResponseBuilder().add_response(
            cert=quien.cert, issuer=emisora.cert, algorithm=hashes.SHA1(),
            cert_status=ocsp.OCSPCertStatus.REVOKED if malo else ocsp.OCSPCertStatus.GOOD,
            this_update=AHORA - timedelta(minutes=5), next_update=AHORA + timedelta(hours=8),
            revocation_time=AHORA - timedelta(days=1) if malo else None, revocation_reason=None)
            .responder_id(ocsp.OCSPResponderEncoding.NAME, estado.cert).certificates([estado.cert])
            .sign(estado.clave, hashes.SHA256()).public_bytes(ser.Encoding.DER))


def aprobar(contenido, quien, cambiar=False):
    """Lo que hace GAUDI: una firma invisible con su sello, los datos para comprobarla y un sello del documento."""
    vez = contenido.count(b"/ETSI.CAdES.detached") + 1

    def editar(antes, cambio):
        e, salida = IncrementalPdfFileWriter(BytesIO(antes)), BytesIO()
        cambio(e, salida)
        return salida.getvalue()

    def firmar(e, salida):
        if cambiar:
            pagina, _ = e.find_page_for_modification(0)
            e.register_annotation(pagina, e.add_object(g.DictionaryObject({
                g.pdf_name("/Type"): g.pdf_name("/Annot"), g.pdf_name("/Subtype"): g.pdf_name("/Link"),
                g.pdf_name("/Rect"): g.ArrayObject(map(g.NumberObject, (0, 0, 600, 700)))})))
        cadena = SimpleCertificateStore()
        for a in (emisora, politica):
            cadena.register(ax509.Certificate.load(a.der))
        firmante = signers.SimpleSigner(ax509.Certificate.load(quien.der), keys.PrivateKeyInfo.load(quien.clave_der()), cadena)
        signers.PdfSigner(signers.PdfSignatureMetadata(field_name=f"Firma{vez}", subfilter=SigSeedSubFilter.PADES, md_algorithm="sha256"),
                          signer=firmante, timestamper=sellador).sign_pdf(e, output=salida)

    def con_datos(e, salida):
        firma = e.prev.embedded_regular_signatures[-1]
        DocumentSecurityStore.supply_dss_in_writer(
            e, firma.pkcs7_content.hex().encode(), ocsps=[aocsp.OCSPResponse.load(estado_de(quien))],
            certs=[ax509.Certificate.load(a.der) for a in (quien, emisora, politica, raiz, tsa, estado)],
            crls=[acrl.CertificateList.load(a.anulados()) for a in (raiz, politica, emisora)])
        e.write(salida)

    firmado = editar(editar(contenido, firmar), con_datos)
    return editar(firmado, lambda e, salida: PdfTimeStamper(sellador, field_name=f"Sello{vez}").timestamp_pdf(e, "sha256", output=salida))


def agente():
    """Cada copia se aprueba una sola vez, al rato de aparecer."""
    vistas, quienes = {}, {"gaudi vecina": vecina, "gaudi otro nombre": casada}
    while True:
        time.sleep(0.2)
        modo = leer_modo()
        for copia in (carpeta / "gaudi").glob("firma-*/para-gaudi-*.pdf"):
            if modo == "gaudi espera" or (carpeta / "gaudi/cerrado").exists() or vistas.get(copia) == modo:
                continue
            time.sleep(0.8)
            vistas[copia] = modo
            try:
                firmada = aprobar(copia.read_bytes(), quienes.get(modo, persona), modo == "gaudi cambia")
                destino = copia.with_name("documento firmado.pdf") if modo else copia
                # De a poco, como cuando se la ve a medio escribir.
                with destino.open("wb" if modo else "r+b") as f:
                    f.write(firmada[:-400])
                    f.flush()
                    time.sleep(0.5)
                    f.write(firmada[-400:])
            except Exception as e:  # noqa: BLE001
                print("agente:", repr(e), file=sys.stderr, flush=True)


class Atender(BaseHTTPRequestHandler):
    def do_POST(self):
        datos = responder(unquote(self.path), self.rfile.read(int(self.headers.get("Content-Length", 0))))
        self.send_response(200 if datos is not None else 404)
        self.send_header("Content-Length", str(len(datos or b"")))
        self.end_headers()
        self.wfile.write(datos or b"")

    do_GET = do_POST

    def log_message(self, *_):
        pass


(carpeta / "gaudi").mkdir(exist_ok=True)
Thread(target=agente, daemon=True).start()
servidor = ThreadingHTTPServer(("127.0.0.1", PUERTO), Atender)
if "--" in sys.argv:
    Thread(target=servidor.serve_forever, daemon=True).start()
    entorno = {"PIDI_PRUEBA_TSA": f"{BASE}/tsa", "PIDI_PRUEBA_RAIZ": str(carpeta / "raiz.cer"),
               "PIDI_PRUEBA_TARJETA": str(carpeta / "tarjeta"), "PIDI_PRUEBA_CARPETA": str(carpeta),
               "PIDI_PRUEBA_GAUDI": str(carpeta / "gaudi")}
    sys.exit(subprocess.run(sys.argv[sys.argv.index("--") + 1:], env={**os.environ, **entorno}).returncode)
(carpeta / "lista").touch()
servidor.serve_forever()

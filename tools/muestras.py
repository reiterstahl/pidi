"""Genera los PDF de prueba, siempre idénticos, y el icono de Pidi. Corre en la imagen pidi-muestras.

Uso: tools/muestras.sh. Todo el contenido es inventado: se puede redistribuir con Pidi.

Los PDF que se miden llevan en la primera página el mismo patrón, que el medidor busca en pantalla
(ver crates/medidor/src/patron.rs): un bloque magenta, barras de 2 puntos y una línea de texto.
"""

import io
import math
import multiprocessing
import random
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont
from reportlab import rl_config
from reportlab.lib.pagesizes import A0, A4, A5, LETTER, landscape
from reportlab.lib.pdfencrypt import StandardEncryption
from reportlab.lib.utils import ImageReader
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen.canvas import Canvas

rl_config.invariant = 1
FUENTES = Path("/usr/share/fonts/truetype/dejavu")
pdfmetrics.registerFont(TTFont("Texto", FUENTES / "DejaVuSans.ttf"))
pdfmetrics.registerFont(TTFont("Negrita", FUENTES / "DejaVuSans-Bold.ttf"))
salida = Path(sys.argv[1])
W, H = A4
# Esquina superior izquierda del patrón, en puntos desde arriba a la izquierda.
PATRON_X, PATRON_Y = 170, 130
TOTAL = "TOTAL 1 234 567,89"
PALABRAS = (
    "página lectura documento informe margen columna resultado tabla periodo valor cliente servicio "
    "registro proyecto análisis muestra región equipo entrega cambio nivel fuente detalle resumen "
    "que con para una los las del por según entre sobre cada también después antes durante"
).split()


def nuevo(nombre, tamano=A4, titulo="", **k):
    c = Canvas(str(salida / nombre), pagesize=tamano, pageCompression=1, **k)
    c.setTitle(titulo or nombre)
    c.setAuthor("Pidi")
    return c


def patron(c, negrita="Negrita"):
    x, y = PATRON_X, H - PATRON_Y
    c.setFillColorRGB(1, 0, 1)
    c.rect(x, y - 50, 150, 50, stroke=0, fill=1)
    c.setFillColorRGB(0, 0, 0)
    for i in range(15):
        c.rect(x + 160 + 4 * i, y - 50, 2, 50, stroke=0, fill=1)
    c.setFont(negrita, 18)
    c.drawString(x, y - 78, TOTAL)


def frase(r, n):
    t = " ".join(r.choice(PALABRAS) for _ in range(n))
    return t[0].upper() + t[1:] + "."


def factura(nombre, texto, negrita):
    r = random.Random(7)
    c = nuevo(nombre, titulo="Factura de prueba")
    c.setFont(negrita, 22)
    c.drawString(50, H - 62, "FACTURA 000-123")
    c.setFont(texto, 9)
    c.drawString(50, H - 80, "Comercial Ejemplo S. A. · Documento ficticio para probar Pidi")
    c.drawString(50, H - 94, "Cliente: Ñandú & Asociados · Fecha: 26/12/2026")
    patron(c, negrita)
    y = H - 240
    c.setFillGray(0.9)
    c.rect(50, y - 5, W - 100, 18, stroke=0, fill=1)
    c.setFillGray(0)
    c.setFont(negrita, 9)
    for x, t in ((56, "Cant."), (100, "Descripción"), (400, "Precio"), (480, "Importe")):
        c.drawString(x, y, t)
    c.setFont(texto, 9)
    for i in range(24):
        y -= 18
        cantidad, precio = r.randint(1, 12), r.randint(500, 40000)
        c.drawRightString(80, y, str(cantidad))
        c.drawString(100, y, frase(r, 5)[:52])
        c.drawRightString(440, y, f"{precio:,}".replace(",", " ") + ",00")
        c.drawRightString(530, y, f"{cantidad * precio:,}".replace(",", " ") + ",00")
        c.setStrokeGray(0.8)
        c.line(50, y - 5, W - 50, y - 5)
    c.setFont(negrita, 12)
    c.drawRightString(530, y - 40, TOTAL)
    c.save()


def escaneo():
    """A4 a 300 ppp: una página con ruido de papel, guardada como JPEG."""
    k = 300 / 72
    w, h = 2480, 3508
    r = random.Random(11)
    img = Image.new("RGB", (w, h), (250, 249, 245))
    d = ImageDraw.Draw(img)
    px = lambda v: round(v * k)
    normal = ImageFont.truetype(str(FUENTES / "DejaVuSans.ttf"), px(10))
    negrita = ImageFont.truetype(str(FUENTES / "DejaVuSans-Bold.ttf"), px(18))
    d.text((px(50), px(50)), "RECIBO ESCANEADO", font=negrita, fill=(30, 30, 35))
    x, y = PATRON_X, PATRON_Y
    d.rectangle((px(x), px(y), px(x + 150), px(y + 50)), fill=(255, 0, 255))
    for i in range(15):
        a = x + 160 + 4 * i
        d.rectangle((px(a), px(y), px(a + 2) - 1, px(y + 50)), fill=(0, 0, 0))
    d.text((px(x), px(y + 78)), TOTAL, font=negrita, fill=(0, 0, 0), anchor="ls")
    for i in range(34):
        d.text((px(50), px(240 + 16 * i)), frase(r, 11)[:85], font=normal, fill=(45, 45, 50))
    azar = random.Random(5)
    ruido = Image.frombytes("L", (w // 2, h // 2), azar.randbytes((w // 2) * (h // 2)))
    ruido = ruido.filter(ImageFilter.GaussianBlur(1)).resize((w, h), Image.BILINEAR)
    img = Image.blend(img, Image.merge("RGB", [ruido] * 3), 0.06)
    b = io.BytesIO()
    img.save(b, "JPEG", quality=88)
    b.seek(0)
    c = nuevo("escaneo.pdf", titulo="Escaneo de prueba")
    c.drawImage(ImageReader(b), 0, 0, W, H)
    c.save()


def parrafos(c, r, y, hasta=70, texto="Texto"):
    c.setFont(texto, 9.5)
    while y > hasta:
        c.drawString(50, y, frase(r, 13)[:96])
        y -= 14


def informe():
    r = random.Random(3)
    c = nuevo("informe.pdf", titulo="Informe de prueba")
    colores = [(0.09, 0.42, 0.63), (0.88, 0.45, 0.16), (0.30, 0.60, 0.35), (0.55, 0.35, 0.65)]
    for p in range(16):
        c.setFillGray(0)
        c.setFont("Negrita", 20)
        c.drawString(50, H - 62, f"Capítulo {p + 1}: {frase(r, 3)}")
        if p == 0:
            patron(c)
        base = H - 440
        c.setStrokeGray(0.85)
        for i in range(9):
            c.line(50, base + 22 * i, W - 50, base + 22 * i)
        if p % 2 == 0:
            for s, color in enumerate(colores):
                c.setStrokeColorRGB(*color)
                c.setLineWidth(1.2)
                t = c.beginPath()
                for i in range(1500):
                    v = 90 + 60 * math.sin(i / (90 + 40 * s) + p) + 14 * r.random() + 8 * s
                    x = 50 + i * (W - 100) / 1500
                    t.moveTo(x, base + v) if i == 0 else t.lineTo(x, base + v)
                c.drawPath(t)
        else:
            for i in range(1800):
                c.setFillColorRGB(*colores[i % 4], alpha=0.35)
                x, y = 60 + r.random() * (W - 120), base + 8 + r.random() * 165
                c.circle(x, y, 1.5 + 4 * r.random(), stroke=0, fill=1)
            c.setFillAlpha(1)
        c.setFillGray(0)
        parrafos(c, r, base - 24)
        c.drawCentredString(W / 2, 40, str(p + 1))
        c.showPage()
    c.save()


def largo():
    r = random.Random(1)
    c = nuevo("largo.pdf", titulo="Documento largo de prueba")
    for p in range(800):
        c.setFont("Negrita", 16)
        c.drawString(50, H - 62, f"Página {p + 1} de 800")
        if p == 0:
            patron(c)
        parrafos(c, r, H - 240 if p == 0 else H - 90)
        c.showPage()
    c.save()


def enlaces():
    """Los que se pueden seguir y los que no. La segunda página está girada."""
    c = nuevo("enlaces.pdf", titulo="Enlaces de prueba")
    otros = ["file:///C:/no-existe.txt", "javascript:app.alert(1)", "ftp://ejemplo.com/a", "C:\\no-existe.txt"]
    for p in range(3):
        c.setFont("Negrita", 20)
        c.drawString(50, H - 62, f"Página {p + 1}")
        c.setFont("Texto", 12)
        if p == 0:
            for i, (que, a) in enumerate([
                    ("Una página web", 'https://ejemplo.com/a?b=1&c="d e"'), ("Un correo", "mailto:hola@ejemplo.com"),
                    ("Sin el principio", "www.ejemplo.com/corta")]):
                c.drawString(50, H - 100 - 30 * i, que)
                c.linkURL(a, (50, H - 104 - 30 * i, 200, H - 88 - 30 * i))
            c.drawString(50, H - 190, "A la página 3")
            c.linkAbsolute("", "tercera", (50, H - 194, 200, H - 178))
            c.drawString(50, H - 220, "Escrito: https://ejemplo.com/escrito y nada más")
            for i, a in enumerate(otros):
                c.drawString(50, H - 260 - 30 * i, f"No se abre {i + 1}")
                c.linkURL(a, (50, H - 264 - 30 * i, 200, H - 248 - 30 * i))
        if p == 1:
            c.setPageRotation(90)
            c.drawString(50, H - 100, "Una página web")
            c.linkURL("https://ejemplo.com/girada", (50, H - 104, 200, H - 88))
        if p == 2:
            c.setPageRotation(0)
            c.drawString(50, 300, "Aquí llega el enlace")
            c.bookmarkHorizontalAbsolute("tercera", 316)
        c.showPage()
    c.save()


def marcadores():
    """Una guía con su índice: capítulos abiertos y cerrados, uno larguísimo, y dos en la misma hoja."""
    r = random.Random(3)
    c = nuevo("marcadores.pdf", titulo="Guía de prueba")
    guia = [
        ("1. Qué mejora", []), ("2. Dónde quedó cada cosa", []),
        ("3. Primeros pasos", ["Ingresar y el recorrido inicial", "La barra de arriba", "Cambios sin guardar"]),
        ("4. Productores", ["La lista y el mapa", "La ficha de un productor", "Parcelas"]),
        ("5. Un título que alguien escribió sin pensar en lo angosto que puede ser un índice, y que sigue y sigue", []),
        ("6. Entregas", ["Registrar una entrega", "Trazabilidad de un lote", "Pagos"]),
        ("7. Preguntas frecuentes", []), ("8. Cómo probarla", []),
    ]
    cual = 0
    for n, (capitulo, partes) in enumerate(guia):
        c.setFont("Negrita", 20)
        c.drawString(50, H - 62, capitulo[:48])
        c.bookmarkHorizontalAbsolute(f"m{cual}", H - 40)
        c.addOutlineEntry(capitulo, f"m{cual}", 0, closed=n == 5)
        cual += 1
        if n == 0:
            patron(c)
        parrafos(c, r, H - 240 if n == 0 else H - 90)
        # Las partes van de a dos por hoja.
        for i, parte in enumerate(partes):
            if i % 2 == 0:
                c.showPage()
            y = H - 62 if i % 2 == 0 else H / 2
            c.setFont("Negrita", 14)
            c.drawString(50, y, parte)
            c.bookmarkHorizontalAbsolute(f"m{cual}", y + 18)
            c.addOutlineEntry(parte, f"m{cual}", 1, closed=False)
            cual += 1
        c.showPage()
    c.save()


def tamanos():
    """Páginas de distinto tamaño y rotación. La esquina naranja va siempre arriba a la izquierda."""
    from pypdf import PdfReader, PdfWriter
    from pypdf.generic import NameObject, NumberObject

    hojas = [("A4", A4, 0), ("A4 girada 90", A4, 90), ("Carta girada 180", LETTER, 180),
             ("A5 apaisada girada 270", landscape(A5), 270), ("Recibo de 80 mm", (227, 900), 0),
             ("Plano A0", A0, 0), ("Tarjeta", (243, 153), 0)]
    b = io.BytesIO()
    c = Canvas(b, pageCompression=1)
    for nombre, (w, h), giro in hojas:
        c.setPageSize((w, h))
        # Se dibuja girado al revés, para que al aplicar /Rotate quede derecho.
        vw, vh = (h, w) if giro % 180 else (w, h)
        c.saveState()
        if giro == 90:
            c.translate(w, 0); c.rotate(90)
        elif giro == 180:
            c.translate(w, h); c.rotate(180)
        elif giro == 270:
            c.translate(0, h); c.rotate(270)
        m = min(vw, vh)
        c.setFillColorRGB(1, 0.31, 0.18)
        c.rect(0, vh - m * 0.15, m * 0.15, m * 0.15, stroke=0, fill=1)
        c.setStrokeColorRGB(0, 0, 0.8)
        c.setLineWidth(m / 150)
        c.rect(m / 60, m / 60, vw - m / 30, vh - m / 30)
        c.setFillGray(0)
        c.setFont("Negrita", m / 14)
        c.drawCentredString(vw / 2, vh / 2, nombre)
        c.restoreState()
        c.showPage()
    c.save()
    w = PdfWriter()
    for hoja, (_, _, giro) in zip(PdfReader(b).pages, hojas):
        w.add_page(hoja)[NameObject("/Rotate")] = NumberObject(giro)
    w.add_metadata({"/Producer": "Pidi", "/Title": "Tamaños y rotaciones"})
    w.write(salida / "tamanos.pdf")


def especiales():
    c = nuevo("protegido.pdf", encrypt=StandardEncryption("pidi", "dueno", strength=128))
    c.setFont("Negrita", 24)
    c.drawString(80, 500, "Contraseña: pidi")
    c.save()

    # Se abre sin contraseña, pero el autor no deja copiar, imprimir ni firmar.
    reglas = StandardEncryption("", "dueno", canPrint=0, canCopy=0, canModify=0, canAnnotate=0, strength=128)
    c = nuevo("sin-permisos.pdf", encrypt=reglas)
    c.setFont("Negrita", 24)
    c.drawString(80, 500, "Solo para leer")
    c.save()

    c = nuevo("formulario.pdf", titulo="Formulario lleno")
    c.setFont("Texto", 14)
    c.drawString(80, 700, "Nombre:")
    c.acroForm.textfield(name="nombre", value="VALOR ESCRITO", x=150, y=690, width=300, height=30,
                         fontSize=16, borderWidth=1, forceBorder=True)
    c.save()

    azar = random.Random(13)
    (salida / "danado.pdf").write_bytes(b"%PDF-1.7\n" + azar.randbytes(20_000))
    # Cortado a la mitad: PDFium puede rescatar parte.
    entero = (salida / "informe.pdf").read_bytes()
    (salida / "cortado.pdf").write_bytes(entero[: len(entero) // 2])
    (salida / "vacio.pdf").write_bytes(b"")


def icono():
    """La hoja naranja del logo sobre la tinta de la marca."""
    def dibujar(n):
        k = n / 256
        img = Image.new("RGBA", (n, n))
        d = ImageDraw.Draw(img)
        d.rounded_rectangle([4 * k, 4 * k, 252 * k, 252 * k], 56 * k, fill="#16181D")
        p = lambda x, y: ((128 + (x - 321.5) * 5.4) * k, (128 + (y - 17) * 5.4) * k)
        d.rounded_rectangle([*p(306, 0), *p(337, 34)], 4 * 5.4 * k, fill="#FF4F2E")
        d.polygon([p(326, -1), p(338, -1), p(338, 11)], fill="#16181D")
        d.polygon([p(326, 0), p(337, 11), p(326, 11)], fill="#FFB39E")
        for x, y in ((329, 16), (329, 22), (322, 28)):
            d.line([p(313, y), p(x, y)], fill="#FFF4EF", width=round(2.4 * 5.4 * k))
        return img

    img = dibujar(1024).resize((256, 256), Image.LANCZOS)
    img.save("arte/pidi.ico", sizes=[(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
    img.save("arte/pidi-icono.png")
    # Los iconos de macOS dejan un margen alrededor.
    n = 4096
    justo = dibujar(n).crop([n * 4 // 256, n * 4 // 256, n * 252 // 256, n * 252 // 256])

    def con_margen(lado, margen):
        img = Image.new("RGBA", (lado, lado))
        img.paste(justo.resize((lado - 2 * margen,) * 2, Image.LANCZOS), (margen, margen))
        return img

    con_margen(1024, 100).save("arte/pidi.icns")
    # Los del paquete de la Microsoft Store. Windows elige por el nombre: «scale» es para los mosaicos y las listas,
    # «targetsize» para la barra de tareas y el Explorador, y «unplated» quiere decir sin un cuadro de color detrás.
    logos = Path("tienda/logos")
    logos.mkdir(parents=True, exist_ok=True)
    for escala in (100, 125, 150, 200, 400):
        for nombre, lado, margen in (("StoreLogo", 50, 0), ("Square44x44Logo", 44, 0), ("Square150x150Logo", 150, 27)):
            con_margen(round(lado * escala / 100), round(margen * escala / 100)).save(
                logos / f"{nombre}.scale-{escala}.png", optimize=True)
    for lado in (16, 20, 24, 32, 40, 48, 64, 256):
        for placa in ("", "_altform-unplated", "_altform-lightunplated"):
            con_margen(lado, 0).save(logos / f"Square44x44Logo.targetsize-{lado}{placa}.png", optimize=True)
    con_margen(300, 0).save("tienda/ficha/icono.png", optimize=True)


def instalador():
    """El costado del instalador: el logo de Pidi sobre la tinta de la marca."""
    ancho, alto, k = 328, 628, 4
    fondo, blanco = "#16181D", "#FFFFFF"
    img = Image.new("RGB", (ancho * k, alto * k), fondo)
    d = ImageDraw.Draw(img)
    e = 231 / 336 * k  # el mismo ancho que el logo de Zas en el suyo
    x0, y0 = (ancho * k - 336 * e) / 2, (alto * k - 124 * e) / 2

    def figura(color, *puntos):
        """Rectas (x, y) y curvas (x1, y1, x2, y2, x, y), como en el SVG."""
        linea = [puntos[0]]
        for q in puntos[1:]:
            if len(q) == 2:
                linea.append(q)
                continue
            a, b, c, f = linea[-1], q[:2], q[2:4], q[4:]
            for i in range(1, 41):
                t, u = i / 40, 1 - i / 40
                linea.append(tuple(u**3 * a[j] + 3 * u * u * t * b[j] + 3 * u * t * t * c[j] + t**3 * f[j]
                                   for j in (0, 1)))
        d.polygon([(x0 + x * e, y0 + y * e) for x, y in linea], fill=color)

    def punto(color, x):
        d.ellipse([x0 + (x - 17) * e, y0, x0 + (x + 17) * e, y0 + 34 * e], fill=color)

    figura(blanco, (0, 0), (59, 0), (86, 0, 104, 16, 104, 42), (104, 68, 86, 84, 59, 84), (28, 84),
           (28, 124), (0, 124))
    figura(fondo, (28, 26), (28, 58), (58, 58), (69, 58, 76, 52, 76, 42), (76, 32, 69, 26, 58, 26))
    figura(blanco, (260, 0), (288, 0), (288, 124), (260, 124), (260, 113), (251, 121, 239, 124, 224, 124),
           (191, 124, 168, 106, 168, 80), (168, 54, 191, 36, 224, 36), (239, 36, 251, 40, 260, 48))
    figura(fondo, (260, 80), (260, 68, 245, 62, 225, 62), (207, 62, 195, 69, 195, 80),
           (195, 91, 207, 98, 225, 98), (245, 98, 260, 92, 260, 80))
    for x in (121, 308):
        figura(blanco, (x, 43), (x + 28, 43), (x + 28, 124), (x, 124))
    punto(blanco, 135)
    punto("#FF4F2E", 322)
    img.resize((ancho, alto), Image.LANCZOS).save("arte/instalador.bmp")


TAREAS = [
    (factura, "factura.pdf", "Texto", "Negrita"),
    (factura, "factura-sin-fuentes.pdf", "Helvetica", "Helvetica-Bold"),
    (escaneo,), (informe,), (largo,), (enlaces,), (marcadores,), (tamanos,), (icono,), (instalador,),
]


def correr(i):
    TAREAS[i][0](*TAREAS[i][1:])


if __name__ == "__main__":
    with multiprocessing.Pool(4) as p:
        p.map(correr, range(len(TAREAS)), chunksize=1)
    especiales()  # corta el informe: necesita que ya exista

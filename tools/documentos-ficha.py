"""Los PDF que se ven en las capturas de la Microsoft Store, en los dos idiomas. Todo es inventado.

Uso, con las letras Lato de Debian (fonts-lato):
  docker run --rm --network none -u "$(id -u):$(id -g)" -v /usr/share/fonts/truetype/lato:/letras -v "$PWD:/src" -w /src \
    pidi-muestras python3 tools/documentos-ficha.py tienda/ficha/documentos
"""

import math
import sys
from pathlib import Path

from reportlab import rl_config
from reportlab.lib.colors import HexColor
from reportlab.lib.pagesizes import A4
from reportlab.lib.utils import simpleSplit
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen.canvas import Canvas

rl_config.invariant = 1
for n in ("Regular", "Bold", "Black", "Italic"):
    pdfmetrics.registerFont(TTFont(n, f"/letras/Lato-{n}.ttf"))
salida = Path(sys.argv[1])
salida.mkdir(parents=True, exist_ok=True)
W, H = A4
M = 62
TINTA, GRIS, NARANJA, CREMA, VERDE, CAFE = map(HexColor, ("#1C1E24", "#6B7078", "#E8472A", "#F6EFE6", "#3F7D5B", "#6A4632"))

T = {
    "es": {
        "guia": "Guía del café", "sub": "De la planta a la taza, en seis hojas", "autor": "Finca Ejemplo · Edición de diciembre",
        "partes": [
            ("La planta", ["El cafeto crece a la sombra, entre los ochocientos y los dos mil metros. Tarda unos tres años en dar su "
                           "primera cosecha, y florece apenas unos días, después de las primeras lluvias.",
                           "Cada flor deja una cereza. Dentro van dos semillas enfrentadas: eso que llamamos granos.",
                           "A más altura, el fruto madura más despacio y el grano sale más denso. Por eso la altura suele aparecer en la bolsa."],
             ["La flor", "La cereza"]),
            ("La cosecha", ["Las cerezas no maduran todas a la vez. Quien recoge a mano vuelve a la misma planta varias veces, y se "
                            "lleva solo las rojas.", "El gráfico muestra cuántas canastas entraron cada mes en la finca. El pico dura "
                            "poco: entre noviembre y enero entra más de la mitad del año."], ["Mes a mes"]),
            ("El beneficio", ["Lavado, honey o natural: son tres maneras de separar la semilla de la fruta, y cada una deja su sabor.",
                              "El lavado da tazas limpias. El natural, dulces y con más cuerpo. El honey queda en el medio."], ["Lavado", "Natural"]),
            ("El tueste", ["En doce minutos el grano pierde agua, gana color y suena dos veces. Entre un sonido y el otro se decide casi todo.",
                           "Un tueste claro deja ver el origen. Uno oscuro sabe más al tueste que al lugar."], []),
            ("La taza", ["Quince gramos de café, doscientos cincuenta de agua, tres minutos. Después, a gusto.",
                         "Si queda amargo, molé más grueso. Si queda ácido, más fino."], ["Proporciones"]),
        ],
        "meses": "E F M A M J J A S O N D".split(), "canastas": "Canastas por mes",
        "factura": "Factura", "numero": "N.º 000-1287", "cliente": "Cliente", "quien": "Librería La Esquina", "fecha": "Fecha", "dia": "18 de diciembre de 2026",
        "cab": ("Descripción", "Cantidad", "Precio", "Importe"),
        "filas": [("Café en grano, tueste claro, 1 kg", 4, 9500), ("Café en grano, tueste medio, 1 kg", 6, 9200), ("Café molido, 500 g", 10, 5100),
                  ("Filtros de papel, 100 unidades", 5, 2400), ("Jarra de vidrio, 600 ml", 2, 14500), ("Molino manual", 1, 38000)],
        "sub_total": "Subtotal", "imp": "Impuesto (13 %)", "total": "Total", "mon": "₡", "gracias": "Gracias por su compra.",
        "contrato": "Contrato de suministro",
        "clausulas": ["Finca Ejemplo S. A. entregará a Librería La Esquina diez kilogramos de café por mes, durante un año.",
                      "El precio acordado es de ₡9 200 por kilogramo y no cambia mientras dure este contrato.",
                      "Las entregas se hacen el primer martes de cada mes, en el local del comprador.",
                      "Cualquiera de las partes puede terminarlo con treinta días de aviso, por escrito."],
        "clausula": ("Primera. Objeto", "Segunda. Precio", "Tercera. Entregas", "Cuarta. Terminación"),
        "leido": "Leído el documento, las partes lo firman digitalmente.",
    },
    "en": {
        "guia": "A guide to coffee", "sub": "From the plant to the cup, in six pages", "autor": "Example Farm · December edition",
        "partes": [
            ("The plant", ["Coffee grows in the shade, somewhere between eight hundred and two thousand meters. It takes about three "
                           "years to give its first harvest, and it blooms for only a few days, right after the first rains.",
                           "Each flower leaves one cherry. Inside there are two seeds, face to face: the ones we call beans.",
                           "The higher the farm, the slower the fruit ripens and the denser the bean. That's why the altitude is often on the bag."],
             ["The flower", "The cherry"]),
            ("The harvest", ["Cherries don't ripen all at once. Hand pickers come back to the same plant several times, and take only "
                             "the red ones.", "The chart shows how many baskets came in each month. The peak is short: more than half of "
                             "the year comes in from November to January."], ["Month by month"]),
            ("Processing", ["Washed, honey or natural: three ways of parting the seed from the fruit, and each one leaves its own flavor.",
                            "Washed coffees are clean in the cup. Naturals are sweet, with more body. Honey sits in between."], ["Washed", "Natural"]),
            ("Roasting", ["In twelve minutes the bean loses water, takes on color and cracks twice. Almost everything is decided between "
                          "one crack and the other.", "A light roast lets you taste the origin. A dark one tastes more of the roast than of the place."], []),
            ("The cup", ["Fifteen grams of coffee, two hundred and fifty of water, three minutes. After that, it's up to you.",
                         "Too bitter? Grind coarser. Too sour? Grind finer."], ["Proportions"]),
        ],
        "meses": "J F M A M J J A S O N D".split(), "canastas": "Baskets per month",
        "factura": "Invoice", "numero": "No. 000-1287", "cliente": "Bill to", "quien": "The Corner Bookshop", "fecha": "Date", "dia": "December 18, 2026",
        "cab": ("Description", "Quantity", "Price", "Amount"),
        "filas": [("Coffee beans, light roast, 1 kg", 4, 19), ("Coffee beans, medium roast, 1 kg", 6, 18.4), ("Ground coffee, 500 g", 10, 10.2),
                  ("Paper filters, pack of 100", 5, 4.8), ("Glass carafe, 600 ml", 2, 29), ("Hand grinder", 1, 76)],
        "sub_total": "Subtotal", "imp": "Tax (13%)", "total": "Total", "mon": "$", "gracias": "Thank you for your business.",
        "contrato": "Supply agreement",
        "clausulas": ["Example Farm Ltd. will deliver ten kilograms of coffee per month to The Corner Bookshop, for one year.",
                      "The agreed price is $18.40 per kilogram, and it doesn't change while this agreement lasts.",
                      "Deliveries take place on the first Tuesday of each month, at the buyer's shop.",
                      "Either party may end it with thirty days' notice, in writing."],
        "clausula": ("One. Purpose", "Two. Price", "Three. Deliveries", "Four. Termination"),
        "leido": "Having read the document, the parties sign it digitally.",
    },
}


def parrafo(c, t, x, y, ancho, letra="Regular", n=12.5, alto=20, color=TINTA):
    c.setFillColor(color)
    c.setFont(letra, n)
    for r in simpleSplit(t, letra, n, ancho):
        c.drawString(x, y, r)
        y -= alto
    return y


def hoja(c, x, y, largo, giro, color):
    c.saveState()
    c.translate(x, y)
    c.rotate(giro)
    p = c.beginPath()
    p.moveTo(0, 0)
    p.curveTo(largo * .3, largo * .32, largo * .75, largo * .26, largo, 0)
    p.curveTo(largo * .75, -largo * .26, largo * .3, -largo * .32, 0, 0)
    c.setFillColor(color)
    c.drawPath(p, stroke=0, fill=1)
    c.setStrokeColor(CREMA)
    c.setLineWidth(largo / 60)
    c.line(largo * .06, 0, largo * .9, 0)
    c.restoreState()


def rama(c, x, y, e):
    for i, (dx, dy, g) in enumerate(((0, 0, 20), (0, 0, 160), (6, 70, 32), (6, 70, 148), (10, 140, 48), (10, 140, 132))):
        hoja(c, x + dx * e, y + dy * e, 118 * e, g, VERDE if i % 2 else HexColor("#2F6248"))
    c.setStrokeColor(CAFE)
    c.setLineWidth(5 * e)
    c.line(x, y - 60 * e, x + 11 * e, y + 170 * e)
    for dx, dy, r in ((-20, 12, 15), (16, 4, 16), (-10, -14, 15), (26, 78, 14), (-10, 84, 15), (8, 66, 14)):
        c.setFillColor(NARANJA)
        c.circle(x + dx * e, y + dy * e, r * e, stroke=0, fill=1)
        c.setFillColor(HexColor("#FF9A80"))
        c.circle(x + (dx - 4) * e, y + (dy + 5) * e, r * .28 * e, stroke=0, fill=1)


def grano(c, x, y, e, giro, color):
    c.saveState()
    c.translate(x, y)
    c.rotate(giro)
    c.setFillColor(color)
    c.ellipse(-30 * e, -20 * e, 30 * e, 20 * e, stroke=0, fill=1)
    p = c.beginPath()
    p.moveTo(-28 * e, 0)
    p.curveTo(-10 * e, 12 * e, 10 * e, -12 * e, 28 * e, 0)
    c.setStrokeColor(CREMA)
    c.setLineWidth(3 * e)
    c.drawPath(p)
    c.restoreState()


def dibujo(c, n, y, t):
    """Lo que ilustra cada parte, en una franja de 230 puntos desde `y` para abajo."""
    c.setFillColor(CREMA)
    c.roundRect(M, y - 230, W - 2 * M, 230, 12, stroke=0, fill=1)
    x, base = W / 2, y - 230
    if n == 0:
        rama(c, x - 4, base + 52, .6)
    elif n == 1:
        c.setFont("Bold", 11)
        c.setFillColor(GRIS)
        c.drawString(M + 22, y - 28, t["canastas"])
        for i, v in enumerate((132, 96, 52, 20, 8, 4, 4, 10, 26, 58, 118, 150)):
            bx = M + 26 + i * 36
            c.setFillColor(NARANJA if v > 100 else HexColor("#EBA08F"))
            c.roundRect(bx, base + 34, 24, v, 3, stroke=0, fill=1)
            c.setFillColor(GRIS)
            c.setFont("Regular", 10)
            c.drawCentredString(bx + 12, base + 18, t["meses"][i])
    elif n == 2:
        for i, color in enumerate(("#D9C9A3", "#C08B4B", "#8A3B24")):
            c.setFillColor(HexColor(color))
            c.circle(M + 105 + i * 131, base + 115, 52, stroke=0, fill=1)
            grano(c, M + 105 + i * 131, base + 115, 1.05, 35, HexColor("#FFF8EE" if i else "#8C7B52"))
    elif n == 3:
        for i, color in enumerate(("#A9B07A", "#C99A5B", "#9A6236", "#6A4028", "#3E261B")):
            grano(c, M + 58 + i * 89, base + 115, 1.2, 60, HexColor(color))
    else:
        c.setFillColor(NARANJA)
        p = c.beginPath()
        p.moveTo(x - 75, base + 140)
        p.lineTo(x + 75, base + 140)
        p.curveTo(x + 75, base + 60, x + 45, base + 42, x, base + 42)
        p.curveTo(x - 45, base + 42, x - 75, base + 60, x - 75, base + 140)
        c.drawPath(p, stroke=0, fill=1)
        c.setStrokeColor(NARANJA)
        c.setLineWidth(11)
        c.arc(x + 48, base + 72, x + 108, base + 128, -80, 165)
        c.setFillColor(CAFE)
        c.ellipse(x - 75, base + 126, x + 75, base + 154, stroke=0, fill=1)
        c.setStrokeColor(HexColor("#CDBFB0"))
        c.setLineWidth(5)
        for dx in (-26, 0, 26):
            p = c.beginPath()
            p.moveTo(x + dx, base + 166)
            p.curveTo(x + dx + 14, base + 180, x + dx - 14, base + 192, x + dx, base + 208)
            c.drawPath(p)


def guia(idioma, t):
    c = Canvas(str(salida / f"{t['guia']}.pdf"), pagesize=A4, pageCompression=1)
    c.setTitle(t["guia"])
    c.setAuthor("Pidi")
    c.setFillColor(CREMA)
    c.rect(0, 0, W, H, stroke=0, fill=1)
    rama(c, W / 2 + 10, 250, 1.75)
    parrafo(c, t["guia"], M, H - 120, W - 2 * M, "Black", 46, 50)
    parrafo(c, t["sub"], M, H - 152, W - 2 * M, "Regular", 17)
    parrafo(c, t["autor"], M, 48, W - 2 * M, "Regular", 11, color=GRIS)
    c.showPage()
    for n, (titulo, parrafos, puntos) in enumerate(t["partes"]):
        c.bookmarkHorizontalAbsolute(f"p{n}", H)
        c.addOutlineEntry(titulo, f"p{n}", 0, closed=False)
        parrafo(c, str(n + 1), M, H - 78, 100, "Black", 15, color=NARANJA)
        parrafo(c, titulo, M, H - 112, W - 2 * M, "Black", 32)
        dibujo(c, n, H - 140, t)
        y = H - 412
        for p in parrafos:
            y = parrafo(c, p, M, y, W - 2 * M, "Regular", 16, 25) - 13
        for i, p in enumerate(puntos):
            c.bookmarkHorizontalAbsolute(f"p{n}-{i}", y + 18)
            c.addOutlineEntry(p, f"p{n}-{i}", 1)
        parrafo(c, f"{n + 2}", W - M - 6, 40, 50, "Regular", 10.5, color=GRIS)
        parrafo(c, t["guia"], M, 40, 300, "Regular", 10.5, color=GRIS)
        c.showPage()
    c.save()


def factura(idioma, t):
    def plata(v):
        return f"₡{v:,.0f}".replace(",", " ") if idioma == "es" else f"${v:,.2f}"

    c = Canvas(str(salida / f"{t['factura']} 1287.pdf"), pagesize=A4, pageCompression=1)
    c.setTitle(t["factura"])
    c.setAuthor("Pidi")
    grano(c, M + 22, H - 72, .72, 35, CAFE)
    parrafo(c, t["autor"].split(" ·")[0], M + 54, H - 78, 300, "Bold", 16)
    parrafo(c, t["factura"], M, H - 170, 300, "Black", 38)
    parrafo(c, t["numero"], M, H - 194, 300, "Regular", 13, color=GRIS)
    for i, (a, b) in enumerate(((t["cliente"], t["quien"]), (t["fecha"], t["dia"]))):
        parrafo(c, a, M + i * 240, H - 246, 200, "Bold", 10.5, color=GRIS)
        parrafo(c, b, M + i * 240, H - 264, 230, "Regular", 13.5)
    y = H - 326
    xs = (W - M - 190, W - M - 95, W - M)
    c.setFont("Bold", 10.5)
    c.setFillColor(GRIS)
    c.drawString(M, y, t["cab"][0])
    for x, r in zip(xs, t["cab"][1:]):
        c.drawRightString(x, y, r)
    suma = 0
    c.setStrokeColor(HexColor("#DDDFE3"))
    for d, n, p in t["filas"]:
        c.line(M, y - 12, W - M, y - 12)
        y -= 33
        suma += n * p
        c.setFillColor(TINTA)
        c.setFont("Regular", 12.5)
        c.drawString(M, y, d)
        for x, r in zip(xs, (str(n), plata(p), plata(n * p))):
            c.drawRightString(x, y, r)
    c.line(M, y - 12, W - M, y - 12)
    y -= 48
    for a, v in ((t["sub_total"], suma), (t["imp"], suma * .13)):
        c.setFont("Regular", 12.5)
        c.setFillColor(GRIS)
        c.drawRightString(W - M - 130, y, a)
        c.setFillColor(TINTA)
        c.drawRightString(W - M, y, plata(v))
        y -= 24
    c.setFillColor(CREMA)
    c.roundRect(W - M - 270, y - 30, 270, 44, 8, stroke=0, fill=1)
    c.setFillColor(TINTA)
    c.setFont("Black", 19)
    c.drawString(W - M - 252, y - 14, t["total"])
    c.drawRightString(W - M - 14, y - 14, plata(suma * 1.13))
    parrafo(c, t["gracias"], M, 72, 400, "Italic", 12.5, color=GRIS)
    c.save()


def contrato(idioma, t):
    c = Canvas(str(salida / f"{t['contrato']}.pdf"), pagesize=A4, pageCompression=1)
    c.setTitle(t["contrato"])
    c.setAuthor("Pidi")
    parrafo(c, t["contrato"], M, H - 110, W - 2 * M, "Black", 30)
    y = H - 160
    for a, b in zip(t["clausula"], t["clausulas"]):
        y = parrafo(c, a, M, y, W - 2 * M, "Bold", 15, 24)
        y = parrafo(c, b, M, y, W - 2 * M, "Regular", 14.5, 22) - 18
    parrafo(c, t["leido"], M, y - 6, W - 2 * M)
    c.save()


for idioma, t in T.items():
    for f in (guia, factura, contrato):
        f(idioma, t)

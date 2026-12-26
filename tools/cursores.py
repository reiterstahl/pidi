"""Dibuja las dos manos con las que se mueve la página: abierta y cerrada.

python3 tools/cursores.py  ->  crates/pidi/recursos/{mano,puno}.cur
"""

import struct
from pathlib import Path

from PIL import Image, ImageDraw

DESTINO = Path(__file__).parent.parent / "crates/pidi/recursos"
LADOS = (32, 48, 64, 96)  # escalas de 100, 150, 200 y 300 %
FINO = 32  # cuánto más grande se dibuja antes de reducir

# Sobre un cuadro de 32: cada dedo es una línea gruesa de punta redonda.
DEDOS = {
    "mano": [((11.4, 17), (10.2, 9.6), 2.7), ((14.6, 16), (14.2, 7.4), 2.7), ((17.9, 16), (18.3, 7.8), 2.7),
             ((21, 17), (22.2, 10.2), 2.6), ((12, 21.5), (6.9, 16.6), 2.8)],
    "puno": [((11.4, 17), (11.2, 13.4), 2.8), ((14.6, 16), (14.5, 12.2), 2.8), ((17.9, 16), (18, 12.4), 2.8),
             ((21, 17), (21.2, 13.6), 2.7), ((12, 20), (9.2, 17.4), 2.8)],
}
PALMA = [(10.1, 16), (22.3, 16), (22.3, 19.5), (20.6, 25.2), (12.6, 25.2), (9.4, 20.5)]


def linea(d, a, b, ancho, k):
    d.line([a[0] * k, a[1] * k, b[0] * k, b[1] * k], fill=255, width=round(ancho * k))
    for x, y in (a, b):
        r = ancho / 2
        d.ellipse([(x - r) * k, (y - r) * k, (x + r) * k, (y + r) * k], fill=255)


def dibujar(nombre, lado):
    k = lado * FINO // 32 // 2
    n = 32 * k
    silueta = lambda extra: capa(nombre, k, n, extra)
    fuera, dentro = silueta(1.0), silueta(-0.15)
    im = Image.new("RGBA", (n, n), (255, 255, 255, 0))
    im.paste((22, 24, 29, 255), mask=fuera)
    im.paste((255, 255, 255, 255), mask=dentro)
    # Las líneas que separan los dedos.
    d = ImageDraw.Draw(im)
    dedos = DEDOS[nombre][:4]
    largo = 18.6 if nombre == "mano" else 16.4
    for (a, b, _), (c, e, _) in zip(dedos, dedos[1:]):
        arriba = ((b[0] + e[0]) / 2, max(b[1], e[1]) + 0.4)
        abajo = ((a[0] + c[0]) / 2, largo)
        d.line([arriba[0] * k, arriba[1] * k, abajo[0] * k, abajo[1] * k], fill=(22, 24, 29, 255), width=round(0.95 * k))
    return im.resize((lado, lado), Image.LANCZOS)


def capa(nombre, k, n, extra):
    m = Image.new("L", (n, n), 0)
    d = ImageDraw.Draw(m)
    for a, b, ancho in DEDOS[nombre]:
        linea(d, a, b, ancho + 2 * extra, k)
    p = [(x * k, y * k) for x, y in PALMA]
    d.polygon(p, fill=255)
    for a, b in zip(PALMA, PALMA[1:] + PALMA[:1]):
        linea(d, a, b, max(2.4 + 2 * extra, 0.1), k)
    return m


def cur(imagenes):
    """Cada tamaño en 32 bits, con la mano agarrando por su centro."""
    cabecera, cuerpo = struct.pack("<HHH", 0, 2, len(imagenes)), b""
    desde = 6 + 16 * len(imagenes)
    for im in imagenes:
        w, h = im.size
        filas = [im.crop((0, y, w, y + 1)).tobytes("raw", "BGRA") for y in reversed(range(h))]
        paso = (w + 31) // 32 * 4
        mascara = b""
        for y in reversed(range(h)):
            bits = 0
            for x in range(w):
                bits = bits << 1 | (im.getpixel((x, y))[3] < 128)
            mascara += (bits << (paso * 8 - w)).to_bytes(paso, "big")
        datos = struct.pack("<IiiHHIIiiII", 40, w, 2 * h, 1, 32, 0, 0, 0, 0, 0, 0) + b"".join(filas) + mascara
        cabecera += struct.pack("<BBBBHHII", w, h, 0, 0, w // 2, h // 2, len(datos), desde + len(cuerpo))
        cuerpo += datos
    return cabecera + cuerpo


for nombre in DEDOS:
    (DESTINO / f"{nombre}.cur").write_bytes(cur([dibujar(nombre, lado) for lado in LADOS]))

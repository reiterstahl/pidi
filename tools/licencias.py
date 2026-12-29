"""Junta las licencias de las bibliotecas de Rust que van dentro de un programa.

La usa empaquetar.py. Para el complemento: licencias.py destino.txt, en la imagen pidi-compilar. Para la app de
Android: licencias.py destino.txt android. Es la receta de eSign (rust/licencias.py). Falla si aparece una licencia que no se revisó.
"""

import html
import json
import re
import subprocess
import sys
from pathlib import Path

ACEPTADAS = {"MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "CC0-1.0",
             "CDLA-Permissive-2.0", "GPL-3.0-only", "ISC", "MIT-0", "MPL-2.0", "OFL-1.1", "Unicode-3.0", "Unlicense",
             "Zlib", "0BSD"}
NOMBRE = re.compile(r"^(licen[sc]e|copying|notice|unlicense|copyright)", re.I)


def se_cumple(expresion):
    """Si alcanza con licencias aceptadas. Con ellas como «True», una expresión SPDX es una de Python."""
    partes = re.findall(r"\(|\)|[^\s()]+(?:\s+WITH\s+[^\s()]+)?", expresion.replace("/", " OR "))
    return eval(" ".join(p.lower() if p in ("OR", "AND") else p if p in "()" else str(p in ACEPTADAS) for p in partes))


def reunir(espacio, programas, objetivo="x86_64-pc-windows-gnu"):
    """Los títulos y los textos de lo que llevan esos programas del workspace, sin repetir."""
    orden = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", objetivo]
    datos = json.loads(subprocess.run(orden, cwd=espacio, check=True, stdout=subprocess.PIPE).stdout)
    paquetes = {p["id"]: p for p in datos["packages"]}
    nodos = {n["id"]: n for n in datos["resolve"]["nodes"]}
    pendientes, vistos = [i for i, p in paquetes.items() if p["name"] in programas], set()
    assert len(pendientes) == len(programas), f"falta alguno de {programas}"
    while pendientes:
        # Lo que solo se usa para compilar o probar no va dentro del programa.
        if (uno := pendientes.pop()) in vistos or any("proc-macro" in t["kind"] for t in paquetes[uno]["targets"]):
            continue
        vistos.add(uno)
        pendientes += [d["pkg"] for d in nodos[uno]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]

    titulos, malas, grupos = [], [], {}
    for p in sorted((paquetes[i] for i in vistos if paquetes[i]["source"]), key=lambda p: (p["name"], p["version"])):
        nombre, carpeta = f"{p['name']} {p['version']}", Path(p["manifest_path"]).parent
        if p["license"] and not se_cumple(p["license"]):
            malas.append(f"{nombre}: {p['license']}")
        titulos.append(f"{nombre} ({p['license'] or 'ver el texto'})  {p['repository'] or ''}".rstrip())
        rutas = {r for r in carpeta.iterdir() if r.is_file() and NOMBRE.match(r.name)}
        if p["license_file"]:
            rutas.add(carpeta / p["license_file"])
        if p["name"] == "esign-motor":
            # Las letras y el mapa del cielo con que se dibuja el aviso.
            raiz = carpeta.parent
            propias = [raiz / "LICENSE", *sorted(raiz.glob("datos/LICENCIA*")), *sorted(raiz.glob("web/fuentes/OFL*.txt"))]
            assert len(propias) > 4, "faltan las licencias de las letras"
            for r in propias:
                grupos[str(r)] = (r.read_text("utf-8").strip(), [f"eSign: {r.stem}"])
        for r in sorted(rutas):
            texto = r.read_text("utf-8", "replace").strip()
            grupos.setdefault(re.sub(r"\s+", " ", texto), (texto, []))[1].append(nombre)
    if malas:
        sys.exit("Licencias sin revisar:\n" + "\n".join(malas))
    print(f"{', '.join(programas)}: {len(titulos)} bibliotecas, {len(grupos)} textos")
    raya = "=" * 100
    bloques = [f"{raya}\n{', '.join(quienes)}\n{raya}\n\n{texto}" for texto, quienes in grupos.values()]
    return "\n".join(titulos) + "\n\n" + "\n\n".join(bloques) + "\n"


def sin_marcas(pagina):
    """Una página de licencias como texto. Cada licencia va entera una vez; donde se repite, se dice."""
    vistas = {}

    def una(m):
        texto = html.unescape(m[1]).strip()
        clave = re.sub(r"\s+", " ", texto)
        if clave in vistas:
            return f"\n\n[Igual a la licencia {vistas[clave]}]\n\n"
        vistas[clave] = len(vistas) + 1
        return html.escape(f"\n\n[Licencia {vistas[clave]}]\n\n{texto}\n\n")

    cuerpo = re.sub(r"<pre>(.*?)</pre>", una, pagina.split("<body>")[1], flags=re.S)
    renglones = [r.strip() if "<" in r else r.rstrip() for r in cuerpo.split("\n")]
    texto = html.unescape(re.sub(r"<[^>]*>", "", "\n".join(renglones)))
    return re.sub(r"\n\s*\n", "\n\n", texto).strip()


def para_android(destino):
    """Todo lo de la app en un solo texto: PDFium, lo de Pidi y lo de la firma."""
    pdfium = Path("terceros/pdfium/android-arm64")
    raya = "=" * 60
    sueltas = [("Pidi", Path("LICENSE")), ("PDFium", pdfium / "LICENSE")]
    sueltas += [(f"PDFium: {a.stem}", a) for a in sorted((pdfium / "licenses").iterdir())]
    partes = ["Pidi se distribuye con la licencia GNU GPL 3.0 e incluye el trabajo de estos proyectos. Su código está en "
              "https://github.com/reiterstahl/pidi y el del motor de firma, en https://github.com/reiterstahl/esign."]
    for quien, a in sueltas:
        texto = a.read_text("utf-8", "replace").strip()
        partes.append(f"{raya}\n{quien}\n{raya}\n\n{sin_marcas(texto) if a.suffix == '.html' else texto}")
    partes += [reunir(".", ["pidi-android"], "aarch64-linux-android"),
               reunir("complementos", ["pidi-firma-movil"], "aarch64-linux-android")]
    destino.parent.mkdir(parents=True, exist_ok=True)
    destino.write_text("\n\n".join(partes).replace("=" * 100, raya), "utf-8", newline="\n")


if __name__ == "__main__":
    if sys.argv[2:] == ["android"]:
        sys.exit(para_android(Path(sys.argv[1])))
    cabeza = ("Pidi x eSign se distribuye con la licencia GNU GPL 3.0 e incluye el trabajo de estos proyectos. Su código "
              "está en https://github.com/reiterstahl/pidi y el del motor, en https://github.com/reiterstahl/esign.\n\n")
    Path(sys.argv[1]).write_text(cabeza + reunir("complementos", ["pidi-firma"]), "utf-8-sig", newline="\r\n")

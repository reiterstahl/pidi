<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="arte/pidi-animado-fondo-oscuro.svg">
  <img src="arte/pidi-animado.svg" width="320" alt="Pidi">
</picture>

**Doble clic en una factura y ya puedes leer el total.**

</div>

Pidi es un lector de PDF de escritorio, hermano de [Zas](https://github.com/reiterstahl/zas). Está escrito en Rust y dibuja con PDFium. Queremos que sea el más rápido del mundo; no lo vamos a decir hasta tener mediciones que cualquiera pueda repetir.

**Estado: prototipo 0.1.0 para Windows x64.** Abre un PDF, muestra una página por vez, navega y cambia el zoom. En macOS todavía no hay ventana.

## Compilar y probar

Se compila desde Linux, con Docker. No hace falta instalar Rust ni PDFium.

```bash
tools/compilar.sh --pruebas   # programa, pruebas, clippy y formato; deja dist/Pidi-portable-*.zip
tools/probar-wine.sh          # usa Pidi como una persona, en Wine; capturas en .cache/humo
```

En Windows, con el zip descomprimido:

```
pidi.exe muestras\factura.pdf
medidor.exe
```

Las teclas y la guía de prueba están en [docs/LEEME.txt](docs/LEEME.txt).

## Dónde está cada cosa

| Carpeta | Qué hay |
|---|---|
| `crates/nucleo` | PDFium, el hilo de trabajo y el cálculo del encuadre. Sirve para cualquier sistema |
| `crates/pidi` | La ventana de Windows |
| `crates/medidor` | Mide desde afuera cuánto tarda cualquier lector |
| `muestras` | PDF de prueba, inventados y redistribuibles. Se generan con `tools/muestras.sh` |
| `docs` | [Decisiones](docs/decisiones.md), [traspaso a Codex](docs/handoff-codex.md) y el [encargo original](docs/prompt-semilla.md) |

## PDFium

`tools/pdfium.sh` baja la versión 8230 de [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) y comprueba su huella SHA-256. `pdfium.dll` y sus licencias van dentro del zip: Pidi no descarga nada al abrirse.

## Privacidad

Pidi no se conecta a Internet ni modifica los documentos. No ejecuta el JavaScript de los PDF ni abre enlaces.

## Licencia

GPL-3.0, como Zas. PDFium y las demás bibliotecas conservan las suyas, incluidas en la carpeta `licencias` del zip.

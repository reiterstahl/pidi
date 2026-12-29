# Traspaso a Codex

## Estado

| | Windows x64 | macOS |
|---|---|---|
| Compila | Sí, cruzado desde Linux | Sí, en una Mac. Desde Linux solo se revisan los tipos |
| Pruebas del núcleo | En Linux x64, con PDFium 8230 | En Apple Silicon y en Intel: flujo «Mac» |
| Uso con ventana | En Wine: 20 escenas | En macOS 15 y 26, con `probar-mac` |
| Windows real | Windows 11, 4K a 150 %: pasa `tools/probar-windows.ps1` | — |

Pendientes y cómo comprobarlos:

- **Windows real:** faltan arrastrar y soltar y pasar la ventana a una pantalla con otra escala.
- **Firmas en Windows real:** lo que toque `firmas.rs` se prueba con el flujo «Windows» de Actions, a mano o subiendo una rama `prueba-windows/…`. Wine se comporta distinto y no alcanza. La prueba usa el puerto 47611 de la propia computadora.
- **Uso completo en Windows real:** el flujo «Windows» corre `tools/probar-windows.ps1 -Entero`, que además copia al portapapeles, instala, abre un PDF por la asociación de Pidi y desinstala. En una PC prestada va sin `-Entero`.
- **Parpadeos y tiempos:** el flujo «Windows» compara con `main` y deja los cuadros grabados en `cuadros`. En una PC: `medidor.exe --parpadeo --documento muestras\factura.pdf`.
- **Memoria al compilar:** los guiones usan `tools/turnos.sh` para no lanzar demasiado a la vez.
- **Pruebas en cada PR:** el flujo «Pruebas» compila y prueba con Wine en los equipos de GitHub. Nunca conectar un ejecutor propio: en un repositorio público, cualquiera podría correr código en él con un PR.
- **Complemento de firma:** `tools/compilar-firma.sh --pruebas`, y después `tools/probar-firma.sh` (motor, con pyHanko) y `tools/probar-firma-wine.sh` (con ventanas). El flujo «Windows» lo prueba en un Windows real. El 27/12/2026 firmó con una tarjeta de verdad: eso solo lo prueba una persona, con su PIN, porque tres equivocados la bloquean. Ese día también firmó con el Agente GAUDI y un teléfono de verdad; las pruebas usan el agente de mentira de `tools/autoridad.py`.
- **Núcleo en un Mac:** `tools/pdfium.sh mac-univ && cargo test -p pidi-nucleo`.
- **La app de macOS:** el flujo «Mac» la arma y la usa al subir una rama `mac/…`. Deja el dmg y las capturas. Falta que la pruebe una persona, con trackpad y con una impresora.

**Alcance actual: Windows, y macOS en preparación.** Rolando pidió empezar con macOS el 29/12/2026. Falta comprobar firmas y firmar.

## Lanzar

```
pidi.exe [documento.pdf] [--tiempos archivo.jsonl] [--salir] [--idioma es|en]
```

`--tiempos` agrega una línea JSON al mostrar la primera página. `--salir` cierra apenas se escribe. Sin `--tiempos` no se guarda ninguna marca. Nunca se escribe la ruta ni el contenido del documento.

## Marcas

Milisegundos desde que Windows creó el proceso, con reloj monotónico. Están ordenadas por tiempo; la ventana y PDFium avanzan en paralelo.

| Marca | Qué mide |
|---|---|
| `inicio` | Primera línea de Pidi. Lo anterior es del sistema |
| `motor_inicio` | El hilo de PDFium empieza |
| `motor_en_memoria` | DLL cargada y funciones resueltas |
| `motor_listo` | PDFium inicializado |
| `documento_inicio` / `documento_abierto` | Abrir el archivo y leer su estructura |
| `pagina_interpretada` | Primera página cargada, con su tamaño |
| `dibujo_inicio` / `dibujo_fin` | Rasterización, incluida la reserva del mapa |
| `ventana_creada` | Ventana creada, todavía oculta |
| `ventana_preparada` | Ya mostrada, pero tapada por el compositor y sin activar |
| `letras_cargadas` | Un hilo aparte terminó de cargar las letras de la barra |
| `barra_ensayada` | Letras cargadas, y barra y fondo pintados en la ventana tapada |
| `lista_de_fuentes_pedida` | Solo si el documento nombra una fuente poco común |
| `respuesta_recibida` | La ventana recibió el mapa |
| `cuadro_entregado_a_gdi` | Página pintada y `GdiFlush` hecho |
| `ventana_destapada` | Se le pidió al compositor mostrarla |
| `compositor_siguiente_cuadro` | Volvió `DwmFlush`. No prueba que la pantalla lo haya mostrado |

El primer cuadro ya tiene la calidad final: los dos hitos del contrato coinciden.

Salida real, **en Wine**. Sirve como ejemplo del formato, no como tiempo:

```json
{"pidi":"0.1.0","pagina_px":[663,938],"ppp":96,"marcas_ms":{"inicio":128.94,"motor_inicio":131.75,"motor_en_memoria":195.59,"motor_listo":208.71,"documento_inicio":250.46,"documento_abierto":258.40,"ventana_creada":273.16,"pagina_interpretada":274.35,"dibujo_inicio":274.35,"dibujo_fin":294.60,"respuesta_recibida":294.84,"cuadro_entregado_a_gdi":333.50,"ventana_destapada":338.78,"compositor_siguiente_cuadro":338.78}}
```

## Documentos

`muestras/`, con huellas en `muestras/HUELLAS.txt`. Los genera `tools/muestras.py` con reportlab, Pillow y pypdf de Debian trixie; el texto es inventado y las fuentes son DejaVu.

| Archivo | Para qué |
|---|---|
| `factura.pdf` | Vectorial, una página, fuentes incrustadas |
| `factura-sin-fuentes.pdf` | La misma con Helvetica sin incrustar: obliga a buscar fuentes del sistema |
| `escaneo.pdf` | JPEG de 2480 × 3508 |
| `informe.pdf` | 16 páginas con curvas y transparencias |
| `largo.pdf` | 800 páginas |
| `tamanos.pdf` | Siete tamaños, con rotaciones de 90, 180 y 270 |
| `sin-permisos.pdf` | Se abre sin contraseña, pero el autor no deja copiar, imprimir ni firmar |
| `formulario.pdf`, `protegido.pdf` (contraseña `pidi`), `danado.pdf`, `cortado.pdf`, `vacio.pdf` | Compatibilidad y errores |

`muestras/firmas/` tiene los firmados, con certificados inventados cuyas claves no se guardaron. Las listas `.crl` son las que entrega el emisor de prueba. `raiz.cer` es la autoridad que solo aceptan las pruebas: nunca hay que instalarla en una computadora.

`muestras/cifradas/` tiene PDF con contraseña y ya firmados, uno por cada cifrado. Los hizo el motor de eSign en sus propias pruebas.

Los cinco primeros llevan el mismo patrón en la primera página: bloque magenta de 150 × 50 puntos en (170, 130), quince barras de 2 puntos y la línea `TOTAL 1 234 567,89`.

## Medidor

Rolando pidió poder medir desde ya, así que `crates/medidor` existe. Parte del de Zas y cambia la detección: el reloj para cuando el bloque está, las quince barras se distinguen **y** hay trazos donde va el total. Una prueba comprueba que rechaza una vista previa borrosa y una página sin texto.

Mide desde `CreateProcessW` hasta la hora de presentación del cuadro que da Desktop Duplication, con precisión de un cuadro. Rota el orden, separa la primera corrida, calcula P95 desde 20 corridas y guarda en `medidas.csv` cada apertura, con el motivo si falló.

## Medidas del motor sin ventana

Exploratorias: Linux x64 en una máquina virtual con un i5-13600H y otros servicios activos. A4 en 1393 × 1970 píxeles, primera apertura del proceso, una sola corrida. El motor carga en menos de 1 ms.

| Documento | Abrir | Interpretar | Dibujar |
|---|---:|---:|---:|
| factura | 0,2 | 2,4 | 14,5 |
| factura-sin-fuentes | 0,1 | 1,2 | 8,8 |
| informe | 0,1 | 2,1 | 21,2 |
| escaneo | 0,2 | 1,4 | 81,3 |

```bash
tools/en-docker.sh cargo run --release -p pidi-nucleo --example dibujar -- \
  terceros/pdfium/linux-x64/lib/libpdfium.so muestras/escaneo.pdf 1 1900 2000 144
```

## Medición en Windows real

Ryzen 9 9900X, 4K a 240 Hz: [informe de la 1.0.0](resultados/2026-12-27-pidi-1.0.0-ryzen-9900x.md). Pidi tarda 37 ms con la factura y 59 con el escaneo; la 0.3.1, en la misma tanda, igual. Se repite con `tools/en-windows.sh <equipo> "--corridas 16"`, que toma unos cinco minutos; `--detalle` agrega memoria y página definitiva, y `--cuadros` guarda lo que vio el detector. Para comparar versiones, agregar `--lector v0.1.1=C:\ruta\pidi.exe`.

**Antes de medir:** que no corra nada más en ese equipo, tampoco los ejecutores de Actions. Y revisar qué programas se meten en los demás: ahí hay MacType, que conviene cerrar desde su ícono junto al reloj (cerrar la ventana no alcanza) porque [cambia el resultado](decisiones.md#orden-de-arranque).

En la factura, la página está dibujada a los 18 ms y la ventana se destapa a los 28: manda preparar la ventana. En el escaneo manda el dibujo, unos 38 ms. Lo próximo por recortar es el JPEG.

## Primera tarea: completar y validar el medidor

1. Contrastar con una grabación que el cuadro elegido sea el correcto, para cada lector.
2. Alinear el área visible. Hoy se informa el zoom de cada lector, pero cada uno abre con su tamaño de ventana.
3. Agregar las condiciones que faltan: caché de archivos fría verificada y aplicación ya abierta.
4. Agregar latencia de página y de zoom, y comparar fidelidad con el mismo recorte y ppp.

## Segunda tarea: Hayro, si el perfil señala al motor

El candidato es `escaneo.pdf`: casi todo su tiempo es dibujo. Antes de cambiar de motor conviene separar cuánto es decodificar el JPEG y cuánto reducirlo. Comparar carga, dibujo, memoria y fidelidad con los mismos documentos, y contar los que no pueda mostrar.

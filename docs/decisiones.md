# Decisiones

Todas se pueden revertir. Las que dependen del rendimiento esperan mediciones en Windows real.

## Enlaces propios con PDFium, no `pdfium-render`

Se evaluó `pdfium-render` 0.9.8. Pidi usa 22 funciones de PDFium y las declara en `crates/nucleo/src/pdfium.rs`.

- `pdfium-render` resuelve la API entera al cargar la biblioteca; Pidi, solo lo que usa.
- Su versión más nueva de la API es la 8179 y el binario es el 8230. Con enlaces propios, la versión se cambia en un solo lugar.
- Pidi dibuja directo en su propio búfer y abandona un dibujo a la mitad.

A cambio, las firmas hay que revisarlas a mano contra los encabezados al cambiar de versión. `Motor` y `Documento` son la única puerta: si aparece un segundo motor, la interfaz común sale de ahí.

## PDFium 8230 sin V8 ni XFA

El JavaScript de un PDF no tiene con qué ejecutarse, y la biblioteca pesa menos. Los formularios se muestran llenos, pero todas las funciones con las que un documento podría actuar van en nulo.

La DLL se carga por su ruta completa y sus dependencias solo desde System32.

**Riesgo abierto:** PDFium interpreta archivos ajenos dentro del proceso de Pidi. Antes de publicar conviene evaluar un proceso aislado y cuánto cuesta al abrir.

## Ventana Win32 directa

Como en Zas: sin framework, para cuidar el arranque. Los botones y el campo son controles de Windows, así que funcionan con lectores de pantalla y teclado. En macOS se usará AppKit con el mismo núcleo.

## Orden de arranque

1. El hilo de PDFium arranca antes que la ventana y recibe el documento con las medidas que la ventana va a tener.
2. La ventana se crea oculta y aparece ya pintada. Si la página tarda más de 150 ms, aparece sin ella.
3. La barra se arma después del primer cuadro.

## Un hilo y sin cola

La mesa guarda una apertura y una página; lo nuevo reemplaza a lo que no empezó. Cada pedido tiene un número, y un dibujo que ya empezó se abandona cuando PDFium pregunta si debe seguir. Interpretar una página no se puede interrumpir: ese resultado se descarta.

En memoria hay un documento, una página interpretada y un mapa de bits del tamaño de la ventana, con cualquier zoom. No hay caché de páginas ni precarga. La lectura del archivo guarda hasta 4 MB.

## Zoom inicial

La página entera, salvo que quede por debajo del 70 %: entonces, todo el ancho.

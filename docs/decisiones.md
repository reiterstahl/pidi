# Decisiones

Todas se pueden revertir. Las que dependen del rendimiento esperan mediciones en Windows real.

## Enlaces propios con PDFium, no `pdfium-render`

Se evaluó `pdfium-render` 0.9.8. Pidi usa 29 funciones de PDFium y las declara en `crates/nucleo/src/pdfium.rs`.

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
2. La ventana se crea y se muestra tapada por el compositor (`DWMWA_CLOAK`) mientras PDFium trabaja. Al llegar la página se pinta y se destapa. Si tarda más de 150 ms, se destapa sin ella.
3. La barra se arma después del primer cuadro.

## Sin la lista de fuentes de Windows

Antes de buscar la primera fuente que un PDF no trae, PDFium enumera todas las instaladas. En la primera medición, interpretar la página tardaba unos 35 ms incluso con un escaneo sin texto; es la causa probable, y falta confirmarlo midiendo.

`fuentes.rs` usa la interfaz pública de PDFium en su versión 2, que no enumera. Helvetica, Times, Courier y sus equivalentes se resuelven igual. Si el documento nombra otra fuente, se arma la lista y el documento se abre de nuevo. Una prueba compara los píxeles de los dos caminos.

## Firmas digitales

- **Quién decide.** PDFium solo entrega los datos. La criptografía y la confianza las pone Windows (`crypt32`, que se carga recién cuando hay una firma).
- **El resumen lo compara Pidi.** En Wine, `CryptMsgControl` da por buena una firma aunque el documento haya cambiado. No se depende de que Windows lo haga.
- **El hueco del `ByteRange`** tiene que contener solo la firma. Si no, podría esconder un cambio.
- **Verde exige que la última firma de una persona llegue al final del archivo.** Un sello de tiempo no alcanza: cualquiera puede alterar un documento y pedir uno.
- **Con varias firmas**, la franja dice desde cuál no hay cambios. Quien firma último responde por lo que se ve.
- **Primero sin conexión, después en línea.** La franja dice enseguida lo que se sabe y se corrige cuando llega la respuesta. Cada certificado espera a la red 10 segundos como máximo. Si nadie contesta, queda en verde y lo aclara.
- **Un desconocido no recibe visitas.** Rolando aceptó la conexión con esa condición. Si falta la autoridad, solo se permite que Windows actualice su lista (`CERT_CHAIN_DISABLE_AIA`). Las direcciones del certificado se usan recién cuando la cadena es confiable.
- **Wine ignora `CERT_CHAIN_DISABLE_AIA`:** visitaba al desconocido, y lo descubrió la prueba. Ahí se omite ese paso, que tampoco serviría porque Wine no actualiza la lista. En Windows la misma prueba tiene que confirmarlo.
- **La fecha de anulación la compara Pidi.** Windows marca el certificado como anulado sin importar cuándo se firmó. Vale si un sello confiable es anterior a la anulación; si no se sabe la fecha, no se disculpa.
- **No valen** los certificados de sitio web, ni los resúmenes MD5 o SHA-1.
- **Un certificado vencido** vale si un sello de tiempo confiable prueba que se usó antes.

Pendiente: distinguir los datos de validación a largo plazo (DSS) de otros agregados, y las firmas en campos anidados, que PDFium no informa.

## Un hilo y sin cola

La mesa guarda una apertura y una página; lo nuevo reemplaza a lo que no empezó. Cada pedido tiene un número, y un dibujo que ya empezó se abandona cuando PDFium pregunta si debe seguir. Interpretar una página no se puede interrumpir: ese resultado se descarta.

En memoria hay un documento, una página interpretada y un mapa de bits del tamaño de la ventana, con cualquier zoom. No hay caché de páginas ni precarga. La lectura del archivo guarda hasta 4 MB.

## Zoom inicial

La página entera, salvo que quede por debajo del 70 %: entonces, todo el ancho.

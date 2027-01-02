# Decisiones

Todas se pueden revertir. Las que dependen del rendimiento esperan mediciones en Windows real.

## Enlaces propios con PDFium, no `pdfium-render`

Se evaluó `pdfium-render` 0.9.8. Pidi usa 40 funciones de PDFium y las declara en `crates/nucleo/src/pdfium.rs`.

- `pdfium-render` resuelve la API entera al cargar la biblioteca; Pidi, solo lo que usa.
- Su versión más nueva de la API es la 8179 y el binario es el 8230. Con enlaces propios, la versión se cambia en un solo lugar.
- Pidi dibuja directo en su propio búfer y abandona un dibujo a la mitad.

A cambio, las firmas hay que revisarlas a mano contra los encabezados al cambiar de versión. `Motor` y `Documento` son la única puerta: si aparece un segundo motor, la interfaz común sale de ahí.

## PDFium 8230 sin V8 ni XFA

El JavaScript de un PDF no tiene con qué ejecutarse, y la biblioteca pesa menos. Los formularios se muestran llenos, pero todas las funciones con las que un documento podría actuar van en nulo.

La DLL se carga por su ruta completa y sus dependencias solo desde System32.

**Riesgo abierto:** PDFium interpreta archivos ajenos dentro del proceso de Pidi. Antes de publicar conviene evaluar un proceso aislado y cuánto cuesta al abrir.

La [revisión de seguridad al abrir PDF](seguridad-pdf.md) propone cómo aislar el motor, limitar los recursos y medir el costo de apertura.

## Ventana Win32 directa

Como en Zas: sin framework, para cuidar el arranque. Los botones y el campo son controles de Windows, así que funcionan con lectores de pantalla y teclado. En macOS se usa AppKit con el mismo núcleo: ver [macOS](#macos).

## Orden de arranque

1. El hilo de PDFium arranca antes que la ventana y recibe el documento con las medidas que la ventana va a tener.
2. La ventana se crea y se muestra tapada por el compositor (`DWMWA_CLOAK`) mientras PDFium trabaja. Al llegar la página se pinta y se destapa. Si tarda más de 150 ms, se destapa sin ella.
3. **Se muestra sin activarla** (`SW_SHOWNOACTIVATE`). Activar costaba unos 20 ms: avisar a los demás programas y cargar el sistema de escritura. Ahora ocurre después del primer cuadro.
4. **El primer cuadro ya trae la barra,** dibujada por la ventana. Los controles se crean después, encima, en el mismo lugar y con el mismo dibujo. La primera vez Windows tarda en cargar las letras, así que un hilo aparte lo hace desde el arranque.

En Windows Server, de 94 a 74 ms hasta el cuadro definitivo en pantalla (mediana de 18 aperturas; 0.1.3 y 0.2.0).

**En una PC con MacType, la barra en el primer cuadro sale cara.** Ese programa se mete en los demás para dibujar sus letras, y la primera que escribe cada proceso le toma entre 20 y 30 ms. En la 0.1.1 eso pasaba después de mostrar la página; desde la 0.2.0 pasa antes. El hilo aparte recupera parte: la ventana se destapa a los 53 ms, contra 59 de la 0.2.0 y 49 de la 0.1.1 (14 aperturas por versión).

**Sin MacType,** cada versión mejoró a la anterior con la factura: la ventana se destapa a los 41 ms en la 0.1.1, 33 en la 0.2.0 y 30 en la 0.3.0 (14 aperturas por versión).

**Mientras abre, Pidi pide no ir más lento** (`ProcessPowerThrottling`). Windows puede bajarle la velocidad a un programa que todavía no está al frente, y Pidi se activa después de mostrar la página. Con el escaneo, la ventana pasó de destaparse a los 59 ms a los 54 (14 aperturas). Activarla antes da lo mismo con el escaneo, pero ocupa unos 15 ms de la ventana, que en un documento liviano se notarían; subir la prioridad del proceso no sirvió. Con la página a la vista, vuelve a decidir Windows.

## Sin parpadeos

`medidor --parpadeo` graba cada cuadro. Lo que se encontró:

- **Al abrir,** los botones nacían vacíos sobre la barra ya dibujada. Se muestran con `SWP_NOREDRAW` y no borran su fondo.
- **Al abrir, a veces,** el compositor destapaba la ventana antes de recibir lo último que se pintó, y por un cuadro se veía lo de atrás. Por eso también se pinta mientras está tapada.
- **Al maximizar,** Windows muestra por un cuadro lo viejo con el tamaño nuevo, aunque lo nuevo se entregue enseguida. Lo tapa la animación de Windows, que antes estaba apagada siempre y ahora solo al abrir y al cerrar. Si la persona la desactivó en Windows, ese cuadro queda.
- **Antes de cambiar de tamaño** (`WM_NCCALCSIZE`) se espera la página nítida, hasta 250 ms, y se deja dibujada la ventana entera. Al arrastrar un borde no se espera.
- **En ese mismo mensaje** hay que completar los tres rectángulos, aunque se pida no copiar nada (`WVR_REDRAW`). Windows resta los dos últimos para mover los controles. Hasta la 0.3.1 Pidi no los completaba: los botones quedaban corridos 8 y 31 píxeles hasta `WM_SIZE`, y a veces «Abrir» se veía dos veces.

- **Al abrir con otra cosa detrás,** el compositor tarda hasta un cuadro en recibir por primera vez lo que pinta una ventana. A 60 Hz, a veces se veía el marco con lo de atrás adentro. Ahora se pinta el fondo apenas existe la ventana, antes de ensayar la barra. No lo elimina del todo: en el Windows de Actions, que no tiene tarjeta gráfica, quedó en 2 de 150 aperturas (8 de 168 en la 0.2.0). Con más muestras, el 27/12/2026: 21 de 360 en la 1.0.0 y 19 de 360 en la 0.3.1, en los mismos equipos. En la PC con Windows 11 y 240 Hz no apareció en 54. En los equipos más rápidos de Actions pasaba en la mitad de las aperturas: la página llega 3 ms después de lo primero que se pinta, y el compositor arma un cuadro cada 16,7 ms.
- **Por eso se espera ese cuadro antes de destapar.** Otro hilo llama a `DwmFlush` apenas se pinta el fondo, y si la página tarda más que eso no se espera nada. En diez equipos de Actions: 319 parpadeos en 600 aperturas sin la espera, 0 en 600 con ella. Cuesta hasta un cuadro y medio de la pantalla: a 60 Hz, la mediana hasta la página subió entre 0 y 25 ms según el equipo. Esperar menos no alcanza: contar cuadros con `DwmGetCompositionTimingInfo` dejó 129 en 300, y esperar solo al próximo refresco, 49 en 300.
- **El medidor pone una lámina lisa detrás de Pidi:** un fondo de escritorio animado no se confunde con un parpadeo, y las imágenes no guardan nada del escritorio.

## Título al ras

Windows 11 reserva una línea para el borde de la ventana. Hay programas que lo hacen invisible, como el módulo `invisible-borders` de Windhawk, y la barra de título, que sí la ocupa, quedaba 2 píxeles más ancha por lado que el contenido (a 150 %).

- **Ensanchar el contenido no sirve:** Windows calcula el marco a partir de él, y el título crece igual.
- **Darle color al borde tampoco:** donde no se dibuja, `DWMWA_BORDER_COLOR` no tiene efecto.
- **Con un color de título propio** (`DWMWA_CAPTION_COLOR`) quedan al ras. Es el de la barra de herramientas.

## Movimiento suave

- **Viene encendido,** salvo que la persona haya desactivado los efectos de animación en Windows. Se cambia con clic derecho.
- **Lo que falta por recorrer baja a un tercio cada 55 ms,** con un paso por cuadro de la pantalla. Los giros de rueda se suman.
- **Un panel táctil no se suaviza:** ya manda pasos chicos y seguidos, y suavizarlos lo atrasaría.
- **Página siguiente y anterior se deslizan en hojas continuas,** hasta seis filas. Más lejos, o si todavía no se sabe cuánto miden las hojas del medio, se salta. Hoja a hoja, el cambio es inmediato.
- Solo se repinta de la barra para abajo.

## Efecto de apertura

Es el de Zas: 220 ms, desde el cursor, con la ventana apareciendo detrás.

- **Viene apagado y no cuesta nada:** nada puede demorar la primera página. Encendido, la hoja empieza a verse unos 20 ms después y llega a su lugar 220 ms más tarde.
- **Lo anima el compositor,** con miniaturas en vivo (`DwmRegisterThumbnail`) de la ventana todavía tapada y de la hoja. No carga Direct3D.
- **Si algo falla,** o si la ventana abre maximizada, Pidi abre como siempre.

## Presentación e impresión

- **Sin ventana de opciones.** Lo único que se elige está en el clic derecho y se guarda en `HKCU\Software\Pidi`.
- **Una sola disposición para todo** (`vista.rs`): una hoja sola es una fila de una. El hilo de PDFium y la ventana la calculan igual, y solo se piden los pedazos que faltan.
- **Imprime el hilo de PDFium,** página por página, y lo que se está leyendo va primero. Al cerrar, Pidi desaparece y termina de mandar lo pendiente.
- **Los formularios se funden con la página** (`FPDFPage_Flatten`) antes de imprimir: `FPDF_RenderPage` no los dibuja y salían vacíos. Es en memoria, sobre una copia que se abre aparte.
- **Se respeta el permiso de imprimir** que puso el autor.

## La barra, con iconos

Desde la 1.6.0. Es la alternativa que eligió Rolo entre cuatro: solo iconos, el nombre debajo, un menú, o el icono con su nombre al lado.

- **Abrir, Guardar, Buscar y Marcadores dicen su nombre** si entran los cuatro. Si no, quedan los cuatro solo con el icono: nunca uno sí y otro no. Cuánto miden se calcula una vez, con el idioma y la letra que haya, y en negrita, para que el elegido no cambie de tamaño.
- **Ancho y Página son solo iconos,** con una raya que los separa del zoom.
- **Los iconos son trazos propios** (`trazos` en `barra.rs`), dibujados como los de la franja. No dependen de las letras de iconos de Windows, que cambian con la versión.
- **Al dejar el ratón encima, un cartel dice el nombre y la tecla.** Es el de Windows, con los colores de Pidi, y se carga recién la primera vez: no demora la primera página. Los lectores de pantalla siguen leyendo el nombre de cada botón.

## Guardar como

- **Está en la barra, en el clic derecho y en Ctrl+S.** En la 1.5.0 no estaba en la barra; con los iconos de la 1.6.0 hubo lugar. Con Mayús también anda, que es como lo piden otros programas.
- **Es una copia exacta** (`nucleo/src/copia.rs`), byte por byte: conserva las firmas, la contraseña, los permisos y la fecha, y también la marca de Windows de que vino de Internet. Por eso no mira los permisos del autor: es el mismo archivo.
- **Se lee por el acceso con el que se abrió.** Si el correo ya borró el adjunto temporal, igual se puede guardar.
- **Nunca reemplaza un archivo.** Se escribe con otro nombre en la carpeta elegida y recién completa toma el suyo, con una operación de Windows que falla si ya hay algo. Si el original cambió desde que se abrió, no se guarda y se dice.
- **Se copia en otro hilo,** así un archivo enorme no frena la lectura. Al cerrar, la ventana desaparece y Pidi termina de guardar, como al imprimir.
- **Al firmar,** la ventana del complemento dice el nombre y la carpeta de la copia, y «Guardar en…» los cambia. Antes solo decía el nombre, y el botón se llamaba «Cambiar…».
- **Falta en Mac.**

## Sin la lista de fuentes de Windows

Antes de buscar la primera fuente que un PDF no trae, PDFium enumera todas las instaladas. En la primera medición, interpretar la página tardaba unos 35 ms incluso con un escaneo sin texto; es la causa probable, y falta confirmarlo midiendo.

`fuentes.rs` usa la interfaz pública de PDFium en su versión 2, que no enumera. Helvetica, Times, Courier y sus equivalentes se resuelven igual. Si el documento nombra otra fuente, se arma la lista y el documento se abre de nuevo. Una prueba compara los píxeles de los dos caminos.

## Firmas digitales

- **Quién decide.** PDFium solo entrega los datos. La criptografía y la confianza las pone Windows (`crypt32`, que se carga recién cuando hay una firma).
- **El resumen lo compara Windows, y en Wine, Pidi.** En Wine, `CryptMsgControl` da por buena una firma aunque el documento haya cambiado, y `CMSG_COMPUTED_HASH_PARAM` da el resumen del documento. En Windows es al revés: ya lo comparó, y ese dato es el resumen de los atributos firmados. La 0.1.0 los comparaba siempre, y todas las firmas buenas salían en rojo. Por eso las firmas se prueban en un Windows real, con el flujo «Windows» de Actions.
- **Qué se puede agregar después de firmar** (`anexos.rs`): datos de comprobación en `/DSS`, los datos del documento y campos sin tamaño con un sello de tiempo. Todo lo demás tiene que seguir igual, objeto por objeto, y ningún objeto nuevo puede ocupar un número que lo firmado ya nombraba. Lo que no se entiende cuenta como cambio. Los números se comparan por su valor: hay programas que, al poner el sello, vuelven a escribir la página con `612` donde decía `612.0`. Con la 1.0.0 eso contaba como un cambio y una firma buena quedaba en ámbar.
- **También puede crecer el árbol de accesibilidad**, porque Word e iText anotan ahí cada campo. Solo puede sumar ramas que apunten a un sello, sin ningún texto, y su tabla tiene que conservar cada entrada anterior. Los metadatos (`/Metadata`) pueden cambiar si nada más los usa.
- **Las referencias comprimidas** (`XRef` y `ObjStm`) y los archivos con las dos tablas se revisan con las mismas reglas, y se miran todos los objetos agregados aunque ninguna tabla los nombre. `miniz_oxide` los descomprime, con un máximo de 64 MB por flujo.
- **Con contraseña se revisa igual,** descifrando (`cifrado.rs`): el mismo texto se cifra distinto cada vez, así que se compara lo que dice. Hasta la 1.1.0 no se sabía leer, y toda firma de largo plazo en un PDF con contraseña quedaba en ámbar. El cifrado es de bibliotecas (`aes`, `md-5`, `sha2`); propio es solo el esquema de claves del formato y RC4, que son veinte líneas. Lo agregado tiene que conservar el mismo `/Encrypt` y el mismo identificador.
- **Los certificados de `/DSS`** ayudan a llegar hasta la autoridad, pero no hacen confiable a nadie.
- **El hueco del `ByteRange`** tiene que contener solo la firma. Si no, podría esconder un cambio.
- **Verde exige que la última firma de una persona llegue al final del archivo.** Un sello de tiempo no alcanza: cualquiera puede alterar un documento y pedir uno.
- **Con varias firmas**, la franja dice desde cuál no hay cambios. Quien firma último responde por lo que se ve.
- **Primero sin conexión, después en línea.** La franja dice enseguida lo que se sabe y se corrige cuando llega la respuesta. Cada certificado espera a la red 10 segundos como máximo. Si nadie contesta, queda en verde y lo aclara.
- **Un desconocido no recibe visitas.** Rolando aceptó la conexión con esa condición. Si falta la autoridad, solo se permite que Windows actualice su lista (`CERT_CHAIN_DISABLE_AIA`). Las direcciones del certificado se usan recién cuando la cadena es confiable.
- **Windows no trae la autoridad de Costa Rica.** No está en la lista de Microsoft (30/12/2026): la ponen los programas de Firma Digital. Si es lo único que falta, la franja lo dice y ofrece `soportefirmadigital.com`. Sigue en ámbar, y Pidi no instala nada: en quién confiar lo decide cada persona. El nombre del emisor lo puede copiar cualquiera, así que solo elige el texto. Si la cadena trae su autoridad, tiene que coincidir la huella que publica el Banco Central; si la verdadera ya está instalada, el aviso no aparece, porque instalarla no arreglaría nada.
- **Wine ignora `CERT_CHAIN_DISABLE_AIA`:** visitaba al desconocido, y lo descubrió la prueba. Ahí se omite ese paso, que tampoco serviría porque Wine no actualiza la lista. En Windows la misma prueba confirma que no lo visita.
- **La fecha de anulación la compara Pidi.** Windows marca el certificado como anulado sin importar cuándo se firmó. Vale si un sello confiable es anterior a la anulación; si no se sabe la fecha, no se disculpa.
- **El certificado lo muestra Windows** (`CryptUIDlgViewCertificateW`), con un clic en la franja. Se abre sin permiso para salir a la red y sin el botón de instalarlo: mirar un certificado no debe avisarle a nadie ni terminar confiando en un desconocido. La prueba en Windows comprueba lo primero.
- **No valen** los certificados de sitio web, ni los resúmenes MD5 o SHA-1.
- **Un certificado vencido** vale si un sello de tiempo confiable prueba que se usó antes.

Pendiente: las firmas en campos anidados, que PDFium no informa.

## Un hilo y sin cola

La mesa guarda una apertura y una página; lo nuevo reemplaza a lo que no empezó. Cada pedido tiene un número, y un dibujo que ya empezó se abandona cuando PDFium pregunta si debe seguir. Interpretar una página no se puede interrumpir: ese resultado se descarta.

En memoria hay un documento, hasta seis páginas interpretadas y los pedazos dibujados: lo que se ve y un margen alrededor, con cualquier zoom. Lo de alrededor se dibuja después de lo visible. La lectura del archivo guarda hasta 4 MB.

## Texto: buscar, seleccionar y copiar

- **La ventana tiene el texto de las hojas que se ven,** con el lugar de cada letra. El hilo de PDFium lo manda después de dibujar, y elegir con el ratón no espera a nadie. Nada de esto pasa antes de la primera página.
- **La búsqueda es propia, no la de PDFium** (`FPDFText_Find…`), que distingue las tildes. Compara textos sin mayúsculas, tildes, ligaduras ni saltos de línea. La ñ sí se distingue: es otra letra.
- **Va página por página en el mismo hilo,** con la prioridad más baja que hay para leer: dibujar siempre pasa antes. Interpretar una página no se puede interrumpir, así que una muy pesada puede demorar la siguiente que se pida.
- **Recuerda hasta 8 millones de letras,** unos 64 MB, para que la búsqueda siguiente no vuelva a leer el documento. Se sueltan al cerrarlo.
- **Lo resaltado se tiñe en una copia del pedazo de página,** antes de pintar el resto: nada se pinta dos veces y nada parpadea.
- **Sobre el texto se elige; en lo demás sigue la manita.** Con el botón del medio, la manita vale en cualquier lado.
- **Lo que abarca varias páginas lo copia el hilo de PDFium.** Si se cierra la ventana mientras tanto, espera a que llegue.

### Copiar con formato

- **Van las dos cosas:** el texto solo, como siempre, y una versión en HTML (`nucleo/src/formato.rs`). Quien pega elige: Word y el correo toman la segunda; el Bloc de notas, la primera.
- **Cómo está escrita cada letra se averigua recién al copiar.** Leerlo con la página demoraría a quien solo lee. Por eso ahora copia siempre el hilo de PDFium, también dentro de una página.
- **El HTML lo escribe Pidi entero.** Del documento salen el texto, escapado; el nombre de la letra, sin ningún signo; y las direcciones que Pidi también abriría. Un PDF no puede colar etiquetas en lo que se pega.
- **Un PDF no tiene párrafos, solo renglones.** Dos se unen si el primero llega al margen y la primera palabra del segundo ya no entraba. En la duda quedan separados: en direcciones, listas y títulos cada renglón es suyo. Las filas de una tabla tampoco se unen, y entre sus columnas queda un espacio ancho. El texto solo conserva los renglones, como antes.
- **Un color que no se vería sobre blanco no se copia,** como el de un título blanco sobre una banda oscura.
- **Lo que no va:** tablas, columnas, subrayados, alineación e imágenes. En un PDF son dibujos sueltos, y adivinarlos mal es peor que no traerlos.

## Enlaces

- **Los abre la persona, nunca el documento.** Solo con un clic, y solo si llevan a `http`, `https`, `mailto` o a otra página del mismo PDF. Los que irían a un archivo, un programa, JavaScript u otro protocolo no se tienen en cuenta: ni cambian el cursor.
- **Se ve a dónde van** en la esquina de abajo, como en un navegador: lo que dice el texto puede ser otra cosa.
- **La dirección se limpia antes de dársela a Windows.** Comillas, espacios y barras invertidas van codificados, porque Windows arma con ella la línea de comandos del navegador.
- **También valen las direcciones escritas** que nadie convirtió en enlace. Las encuentra PDFium.
- **Llegan junto con el texto de las hojas que se ven,** así que no demoran la primera página ni la búsqueda.
- **Un enlace se puede elegir y copiar como cualquier texto:** se sigue al soltar el botón, si el ratón no se movió.

### La seña de una firma

Tocarla hace lo mismo que la franja (pedido de Rolo, 29/12/2026): para la gente, la seña es la firma.

- **Sirve si es un campo de firma que ya tiene una y ocupa lugar en la hoja,** o si lleva el enlace que pone el motor de eSign cuando firma GAUDI, que no deja un campo a la vista.
- **Muestra lo que Pidi comprobó, nunca lo que diga la seña.** Un documento puede traer una dibujada: si no hay ninguna firma, Pidi dice que es solo un dibujo.
- **Si adentro hay un enlace, vale el enlace.**

## Marcadores

- **Solo aparecen si el documento los trae.** En los demás no hay botón, ni renglón en el menú, ni su tecla hace nada.
- **No demoran la primera página.** Al abrir se mira solo si hay un primer marcador, porque el panel le quita ancho a la página y hay que saberlo antes de dibujarla. El índice se lee después, de a tramos de 4 ms, con las páginas y el texto primero. Uno común llega antes de que la ventana se destape, y ahí se pinta junto con la página; uno enorme puede llenarse un instante después.
- **Aparece solo,** porque quien no sabe que el documento trae un índice no lo iba a buscar. Si se lo cierra, Pidi lo recuerda. La página sale desde el primer cuadro en su lugar definitivo, con el panel al lado.
- **No se confía en el índice.** Puede volver sobre sí mismo, no terminar nunca o apuntar a cualquier lado: se leen 10 000 marcadores como mucho, cada uno una sola vez, y a los títulos se les quitan los signos que no se ven.
- **Un marcador solo lleva a una página del mismo documento.** Los que abrirían una dirección, un archivo o un programa se ven más suaves y no hacen nada.
- **La lista es la común de Windows,** dibujada por Pidi. Así la entienden los lectores de pantalla, y se maneja con las teclas de siempre.
- **La parte que se lee es la que está a un cuarto de la altura,** no la del medio: es donde queda un título al ir a él. Después de elegir un marcador, ese queda resaltado hasta que la página se mueva, aunque esté al final de la hoja y no pueda llegar arriba.
- **Si la parte está dentro de un capítulo cerrado,** se resalta el capítulo: el panel no abre ni cierra nada por su cuenta. Tampoco se desplaza solo mientras tiene el ratón encima o el teclado.
- **Un título largo ocupa dos renglones** y termina en puntos suspensivos. No hay desplazamiento hacia los costados.
- **Lo que no toca Windows está en `nucleo/src/indice.rs`,** para que la versión de macOS use lo mismo.

## Contraseñas

- Se piden en la misma ventana, en el lugar de la página.
- Quedan solo en memoria mientras el documento está abierto: PDFium las necesita otra vez si aparece una fuente poco común, y al imprimir, que abre el archivo aparte.
- Copiar e imprimir respetan los permisos del autor. Quien entra con la contraseña del autor los tiene todos.

## Documentos hechos para molestar

Un PDF puede decir cualquier cosa: páginas de kilómetros, millones de enlaces, miles de páginas con el mismo texto. La regla es responder siempre y poder abrir otro después. Lo prueba `nucleo/tests/hostiles.rs`.

- **Las medidas se revisan en un solo lugar** (`vista::medida`): lo que no es un número o pasa de 300 metros se recorta. Hasta la 1.1.0, una página absurda desbordaba las cuentas y dejaba a Pidi esperando para siempre.
- **Si el hilo de PDFium se cae, se empieza de nuevo** y se dice que ese documento está dañado. Cubre los errores de Pidi. Uno de memoria dentro de PDFium todavía se lleva el programa entero: para eso hay que separarlo en otro proceso.
- **Hay topes** para los enlaces y las letras de una página, las firmas y lo que pesan, los resultados de una búsqueda y lo que se copia de una vez. Ninguno se nota en un documento de verdad. Al pasarlos se dice: la búsqueda muestra «200000+», y una copia incompleta no reemplaza lo que había en el portapapeles.
- **Los dibujos no necesitan un tope propio:** se dibuja solo lo que entra en la ventana y un poco alrededor, sin importar el zoom ni el tamaño de la página.
- **Se imprime lo que se leyó.** Si el archivo cambió desde que se abrió, no sale nada y se explica. Para firmar ya era así.
- **Una dirección tiene que decir a dónde va.** No se abren las que esconden el servidor detrás de un usuario (`https://mibanco.com@otro.com`), las que llevan letras invisibles o que dan vuelta el texto, ni un correo que pida adjuntar un archivo.
- **No se pregunta antes de abrir un enlace.** Pidi ya muestra a dónde lleva, solo lo abre un clic, y preguntar siempre enseña a decir que sí sin leer.
- **No se bloquea el archivo mientras se lee.** Impediría guardarlo a quien lo está editando en otro programa.

## Idioma

El de Windows: español si está en español, y si no, inglés. Sin opción en el menú. En español trata de vos, como se habla en Costa Rica (Rolando, 27/12/2026); hasta la 1.1.0 trataba de tú. En lo que se pide que no se haga queda la forma común: «No saques la tarjeta». `--idioma es|en` existe para las pruebas.

**Las letras siguen al idioma** (Rolando, 29/12/2026): cada una es la inicial de lo que hace.

| | Español | Inglés |
|---|---|---|
| Buscar | B | F |
| Marcadores | M | B |
| Firmar | F | S |
| Imprimir | P | P |

- **Lo que ya es costumbre en todos los programas no cambia:** Ctrl+F, Ctrl+P, Ctrl+O, Ctrl+C, Ctrl+A y Ctrl+W valen en los dos idiomas.
- **Con Ctrl, B y M hacen lo mismo que solas.** Ctrl+B es buscar en los programas en español y los marcadores en los navegadores en inglés.
- **Ctrl+S no firma:** todo el mundo lo aprieta para guardar.
- **La letra sale del menú y del teclado por separado,** y una prueba revisa que coincidan.

## Versiones nuevas

Igual que en Zas: el último renglón del menú dice qué versión es y abre `pidi.centeran.com/version/#1.4.1` en el navegador. La página compara y avisa. Pidi no se conecta ni busca solo, y lo que va después del `#` el navegador no lo manda. La última versión se anota a mano en `pidi-web` (`src/textos.js`) al publicar cada una.

## Lector predeterminado

Windows no deja que un programa se elija a sí mismo, ni que borre la elección de otro: por eso la prueba automática llega hasta abrir por la asociación de Pidi. El instalador registra a Pidi y ofrece abrir la Configuración; el menú del clic derecho también, mientras los PDF se abran con otro. La versión portable no está registrada y no lo ofrece.

## Zoom inicial

La página entera, salvo que quede por debajo del 70 %: entonces, todo el ancho.

## El logo de la bienvenida

Si Pidi se abre sin un documento, llega el logo animado, con las medidas y la frase de Zas: es la identidad de la casa. Con un documento no aparece nunca, ni se calcula nada: nada puede demorar la primera página.

- **Lo dibuja `nucleo/src/marca.rs`,** con las mismas piezas y tiempos que `arte/pidi-animado.svg`. Zas usa la tarjeta gráfica; Pidi no la necesita para leer y no la va a cargar para esto. Comparado con el SVG en Chromium en catorce instantes, solo cambia el suavizado de los bordes. Cada cuadro tarda unos 2 ms en la computadora de desarrollo.
- **Empieza cuando la ventana ya se ve,** dura menos de un segundo y queda quieto. Si Windows tiene apagados los efectos de animación, sale quieto desde el principio.
- **Un clic en cualquier lado, o Enter, abre el diálogo.** El clic tiene que empezar y terminar en Pidi, para que no cuente el que lo abrió.

## Pidi x eSign: firmar es un complemento aparte

Está en `complementos/` y sale con la 1.1.0. Pidi sigue siendo un lector: si `firma\pidi-firma.exe` no está a su lado, no hay botón en la barra, ni renglón en el menú, ni nada nuevo que se ejecute al abrir.

- **Se instala con una casilla del mismo instalador,** sin marcar. La alternativa era un instalador aparte, pero obligaba a mantener dos versiones que se entiendan entre sí. El costo es que la descarga pasa de 3,7 a 5,8 MB para todos; quien no marca la casilla queda con los mismos archivos de siempre. Al actualizar se conserva lo que había; `/FIRMA` y `/SINFIRMA` hacen lo mismo sin ventanas. Al quitarlo se borra también lo que recordaba. La versión portable no lo trae.
- **Otro programa y otro workspace.** El motor de eSign trae unas 150 bibliotecas y pesa seis veces lo que Pidi. Así no entran a su `Cargo.lock`, no lo hacen más lento y un problema al firmar no se lleva el documento que se está leyendo.
- **El motor es el de eSign, sin copiarlo:** una dependencia fijada a un commit. Sus errores son textos; `Fallo::de` reconoce los que Pidi explica con palabras propias, y si alguno cambia, cae en el mensaje general.
- **El PIN no pasa por Pidi.** Lo pide una ventana del complemento, que cuelga de la de Pidi. Se manda una sola vez a la tarjeta por cada «Firmar», nunca se repite solo, y se borra de la memoria.
- **Se firma lo que se está viendo.** Pidi recuerda el tamaño y la fecha del archivo con que lo abrió. Si ya son otros, el complemento no firma.
- **Hablan por la entrada y la salida estándar** (`nucleo/src/complemento.rs`), un renglón por mensaje. Al cerrarse Pidi se cierra la entrada, y el complemento termina; si justo está firmando, primero acaba.
- **Un PDF con contraseña se firma sin volver a pedirla,** y la copia conserva la misma, con los mismos permisos. Pidi se la entrega al complemento por la entrada estándar, antes que nada: en los argumentos la vería cualquier otro programa.
- **Si quien lo protegió no deja modificarlo, no se firma.** Hace falta el permiso de modificar o el de anotar, o haberlo abierto con la contraseña de permisos. El que solo deja llenar formularios no alcanza, porque el aviso es algo nuevo en la página.
- **El aviso lo dibuja el mismo código que lo firma,** y Pidi muestra esa imagen sobre la página. La imagen dice cuánto tapa cada punto: donde el diseño no tiene fondo se ve la página, igual que en la copia firmada. El lugar y el tamaño se limitan igual en los dos lados.
- **Todo se maneja desde una franja** debajo de la barra, la alternativa que eligió Rolo entre cinco. Le hace lugar la página en vez de taparla, mide 52 px y crece solo si un problema necesita más renglones. En una ventana angosta deja primero el nombre del diseño, después los iconos y por último la palabra «Cancelar». Si el documento ya tenía una firma, ocupa el lugar de su franja y se lo devuelve al terminar.
- **Hay doce diseños, los de eSign,** y la firma manuscrita de cada persona. El complemento los dibuja en chico con los datos de quien firma, de a uno y después de mostrar el aviso, para no demorarlo. Al elegir otro, Pidi muestra enseguida esa muestra y la cambia por el dibujo nítido cuando llega. Todos miden lo mismo: el aviso no se mueve de lugar.
- **La copia se guarda entera o no se guarda,** nunca encima de algo que ya existe, y el original no se toca.
- **Las pruebas usan una tarjeta de mentira** (`tarjeta-falsa`, un controlador PKCS#11) y una autoridad que atiende en el puerto 47612 de la propia computadora. Solo las acepta el programa compilado con `--features pruebas`; `compilar-firma.sh` revisa que el que se entrega no lo sea. pyHanko, que no comparte código con el motor, valida lo firmado.

### Con el teléfono, por medio del Agente GAUDI

El agente es un programa del Banco Central que firma archivos. No tiene una manera oficial de recibirlos de otro programa: el motor de eSign elige «Agente GAUDI Firmar» en el menú del archivo, como lo haría una persona.

- **Un solo «Firmar» para los dos.** La franja tiene los dos medios, y el complemento recuerda el último que sirvió (`HKCU\Software\Pidi\Firma`, que se borra al desinstalar).
- **Se pregunta solo la identificación, y antes de firmar,** porque el aviso se dibuja antes de que GAUDI diga quién firma. La cédula toma sola la forma 1-2345-6789.
- **El nombre sale de la firma digital:** de la tarjeta, si se usó en esa sesión, o de los certificados personales de Windows, que suele guardar los de cada tarjeta que se conecta. Se busca por el número, sin red y sin tarjeta. Si no aparece, se escribe esa vez.
- **Al firmar se aprende el nombre del certificado,** que queda con el número en ese mismo lugar del registro. Si no era el del aviso, la copia no se guarda: Pidi corrige el nombre y pide aprobarla de nuevo, porque el aviso es parte de lo firmado. Si firmó otra persona, tampoco se guarda.
- **Mientras va bien no aparece ninguna ventana:** la espera se dice en la franja. La del complemento sale si algo falla, o con «Más opciones…», para corregir los datos, cambiar dónde se guarda o señalar la copia firmada. Antes salía siempre, y en Windows se la veía hueca durante un cuadro (medido con `medidor --mirar`): ahora se la destapa ya dibujada.
- **Se firma una copia,** en `%LOCALAPPDATA%\Pidi\GAUDI`. El complemento mira esa carpeta cada segundo y medio: el agente puede firmar la misma copia o dejar otra al lado. Al terminar se borra; si se cancela queda un día, porque el agente podría tenerla abierta.
- **Lo que vuelve se comprueba antes de guardarlo,** sin conexión: que sea la copia que se envió, que lo único nuevo sean firmas y sellos, que valgan y que sean de esa persona.
- **No sirve para un PDF con contraseña:** el agente recibiría una copia que no puede abrir, y no se le entrega una sin proteger. La franja lo dice y ofrece la tarjeta.
- **No sirve para un PDF ya firmado:** agregarle el aviso cambiaría lo que se firmó. Se dice apenas se elige el teléfono.
- **La copia pierde las etiquetas de accesibilidad,** como en eSign: el agente las toca después de firmar y Acrobat lo cuenta como un cambio. El original las conserva.
- **En las pruebas, `autoridad.py` hace de agente.** Lo que no se puede probar así es la entrega al agente verdadero: eso lo tiene que hacer una persona. El 27/12/2026 funcionó, con un teléfono de verdad.

### «Mi firma»

- **El motor de eSign ya la tenía,** con la limpieza de la imagen y su lugar en el aviso. Pidi agrega una ventana propia y dos maneras más de hacerla: dibujarla y escribirla.
- **Es otra ventana del complemento,** no de Pidi: la imagen no pasa por el lector. Se llega desde el panel de los diseños, donde ocupa la última fila.
- **Se guarda por dónde pasó la mano,** no lo que se vio en la pantalla: la imagen se hace después, en grande y con el grueso según la velocidad (`trazo.rs`, que no depende de Windows).
- **No se confía en la imagen que se sube.** El motor la abre con límites, toma solo los puntos y guarda un PNG nuevo, sin los datos que traen las fotos.
- **Los datos del aviso no se pueden tocar,** y la imagen nunca los tapa. Una imagen no prueba nada; la firma digital sí.
- **Para escribirla se usan las letras manuscritas que ya trae Windows.** Si no hay ninguna, esa opción queda apagada.
- **Vive en `%LOCALAPPDATA%\Pidi\Firma`,** y se borra con el complemento.

## macOS

`crates/mac` es una app aparte, con controles de macOS. Lo que decide qué se ve (hojas, zoom, texto elegido, búsqueda, índice, avisos) está en `nucleo/src/lector.rs`, que no conoce ninguna ventana y se prueba en Linux. Pidi para Windows todavía tiene su propia versión de esa parte: pasarla a la común es un cambio sin nada nuevo a la vista, y va aparte.

- **Las hojas van una debajo de la otra de fábrica.** En una Mac se lee deslizando dos dedos. En Windows sigue siendo hoja a hoja. Se cambia con el clic derecho y se recuerda.
- **Donde macOS tiene una costumbre, manda la costumbre** (Rolando, 29/12/2026), aunque Pidi para Windows haga otra cosa.
- **Un solo Pidi, con una ventana por documento.** Sigue abierto al cerrar la última, y ⌘Q sale. Un documento que ya está abierto trae su ventana, y soltar un PDF abre otra. Las pestañas dependen del ajuste de macOS. En Windows, en cambio, cada documento es otro proceso.
- **PDFium atiende a un documento por vez.** Es uno por proceso y no admite varios hilos, así que los documentos hacen fila entre una tarea y la siguiente (`Motor::descansar`). El costo: si un PDF hace caer a PDFium, se cierran todas las ventanas. Para separarlos está el aislamiento, que en macOS sería un proceso aparte por documento.
- **Los menús son los de siempre,** con «Abrir recientes», «Servicios» y «Ayuda». Los números de «Ver» y ⌥⌘3 para el índice son los de Vista Previa; ⌘M minimiza. El menú del clic derecho es corto y sin teclas. Las letras solas también valen y siguen al idioma, igual que en Windows.
- **El campo de buscar está siempre a la vista y no se encoge.** El que se vuelve un botón en las ventanas angostas (`NSSearchToolbarItem`) se abre y se cierra a destiempo en macOS 15, y las teclas terminaban en el lugar equivocado.
- **PDFium va dentro de la app y se carga por su ruta completa.**
- **El menú Servicios se conecta al abrir el menú de Pidi.** Si macOS lo conoce desde el arranque, lo llena con la primera tecla, por si es un atajo de un servicio: en un equipo de GitHub, Pidi se quedaba quieto tres segundos. A cambio, los atajos propios de los servicios valen recién después de abrir ese menú una vez.
- **Imprimir lo hace PDFKit,** que es parte de macOS y se carga recién al pedirlo. Antes se revisa que el archivo no haya cambiado.
- **Las firmas no se comprueban todavía.** La franja avisa que el documento tiene una firma y que Pidi para Mac aún no puede comprobarla. No usa ni verde ni rojo: sería decir algo que no se sabe.
- **La firma de la app es local.** El modo reforzado queda encendido, con una excepción (`disable-library-validation`) para poder cargar PDFium. Con una firma de Apple, esa excepción se quita. Hasta entonces macOS bloquea la primera apertura, y el LEEME del dmg dice qué hacer.
- **Sirve desde macOS 13, en Apple Silicon y en Intel:** es lo que pide PDFium. `probar-mac` la usa con teclado y ratón en los equipos de GitHub, a partir del mismo dmg que se reparte.

## Android

Un prototipo que lee y firma, en `crates/android` y `android/`. El núcleo es el mismo de siempre, en Rust; las pantallas son de Android, en Kotlin y sin bibliotecas aparte.

- **El único permiso es el de Internet,** y es para una sola consulta: si anularon un certificado (ver abajo). Android lo da sin preguntar. Los documentos se los entrega Android, uno por uno. La app no se incluye en las copias de seguridad del teléfono.
- **Solo recibe documentos de otra aplicación (`content://`).** Con una ruta, alguien podría pedirle a Pidi que abra un archivo que es solo de Pidi.
- **De lo que se lee no quedan copias.** Si el documento llega como un chorro, se copia en un archivo que pierde el nombre antes de recibir nada. Así no queda una parte guardada aunque Android cierre a Pidi a la mitad.
- **Abre a todo el ancho,** no a tamaño legible: en un teléfono es lo que se espera. Al girarlo sigue a todo el ancho, si así estaba.
- **Desde Android 10.** El paquete para teléfonos es de 64 bits, y las bibliotecas van alineadas a 16 KB.
- **PDFium corre en el mismo proceso que la app.** Falta separarlo; Android tiene procesos aislados para eso. Desde que la app puede usar Internet importa más: un PDF que lograra tomar el control de PDFium tendría por dónde salir.
- **La llave con la que se firma es de pruebas.** La definitiva, y el nombre `com.centeran.pidi`, se confirman antes de publicar: después no se pueden cambiar.
- **Las licencias van en un solo texto,** en «Acerca de Pidi». Lo junta `tools/licencias.py`.
- `tools/compilar-android.sh` lo arma y `tools/probar-android.sh` lo usa con dedos dentro de un Android. Con `ESCENA=GAUDI` corren solo las escenas que lo digan en el nombre.

### Firmar con GAUDI Móvil

Pidi no firma: pone la seña, le entrega la copia a GAUDI Móvil (`com.bccr.fvacanalmovil`) y comprueba lo que vuelve. Es el mismo recorrido de «Pidi x eSign» con el teléfono, sin el agente en el medio.

- **GAUDI Móvil firma sin dejar nada a la vista.** Por eso la seña se pone antes, y la firma la cubre: si alguien la cambia, la firma deja de valer.
- **La seña dice lo que la persona escribió, así que se comprueba al volver.** Si el nombre no es el del certificado, Pidi lo corrige y ofrece prepararla otra vez. Si la cédula es otra, no se guarda.
- **La copia que vuelve tiene que empezar igual a la que salió.** Así se sabe que es esa y que nadie cambió lo de adentro. Al abrir cualquier PDF se comparan primero solo los últimos 4 KB de la copia: leer no espera por esto.
- **Se entrega solo a GAUDI Móvil, para leer y una vez.** Pidi no aparece en la lista de «Compartir» con esa copia: la elige por su nombre de paquete. El `ContentProvider` está cerrado y no tiene más que esa copia y la firmada.
- **GAUDI Móvil no avisa que terminó,** pero deja lo firmado en `Documents/GAUDIMovil Documentos Firmados`. La persona le permite esa carpeta a Pidi una sola vez, y al volver la copia se abre sola, aunque haya tocado «Finalizar».
- **De esa carpeta se mira lo mínimo.** Solo para leer, solo mientras se espera una copia, y solo lo que apareció después de entregarla y pesa más. Lo encontrado pasa por la misma revisión que lo compartido. Si la persona elige otra carpeta, Pidi no se queda con el permiso. Quien no quiera darlo puede compartir la copia desde GAUDI, como antes.
- **Primero se comprueba todo sin salir,** con la raíz nacional que trae el motor de eSign y lo que haya en el documento. Las autoridades intermedias de Costa Rica también van en Pidi (`complementos/firma-movil/certificados`), porque muchos documentos no las traen. No hacen confiable a nadie.
- **Las reglas son las de Windows.** Qué cambió después de firmar lo decide el núcleo (`dictaminar`), y una tabla de pruebas usa los mismos documentos. Para lo que vuelve de GAUDI se exige más: que sea la copia que se le dio y que la firme la persona de la seña.
- **Verde es que se comprobó todo,** también que el certificado no estaba anulado. Si eso es lo único que falta, la franja dice quién firmó y qué falta saber, sin color. Eso se le pregunta al emisor, como en Windows, y solo si la firma ya llegó a la raíz nacional: un PDF cualquiera no puede avisarle a su autor que lo abrieron. Mientras contesta se puede leer y firmar.
- **Una firma de otro país se muestra como «Dice estar firmado por…».** Rojo es solo para un documento que cambió, o un certificado anulado.
- **La firma va en una biblioteca aparte,** `libpidi_firma_movil.so`, que se carga al firmar o al comprobar. Pesa más que el lector, y así abrir un documento cuesta lo mismo que antes.
- **La seña que se arrastra la dibuja Android** (`PdfRenderer`) y no PDFium, que atiende una cosa por vez. Es el mismo PDF que después se estampa.
- **Quedan copias, por un tiempo.** El original y la que se le dio a GAUDI, hasta que vuelve o un día; la firmada, una semana, por si no se guardó. Están en el lugar privado de Pidi, fuera de las copias de seguridad.
- **Con contraseña no se firma,** ni lo que ya trae una firma: la seña cambiaría un documento firmado.
- `tests/con_gaudi.rs` hace la vuelta entera con una autoridad de mentira. Esas copias son las de `androidTest/assets/gaudi`. La raíz de mentira solo se acepta con `--features pruebas`, y `compilar-android.sh` revisa que lo que se entrega no la tenga.

## Las versiones se compilan en GitHub

Hasta la 1.2.0, lo que se publicaba se compilaba en la computadora de desarrollo. Desde la siguiente lo hace el flujo `publicar.yml`, en equipos de GitHub, a partir de una etiqueta en `main`. Lo pide SignPath para firmar, y además cualquiera puede ver de qué código salió cada archivo.

- **Termina en un borrador.** Publicar lo decide siempre una persona. El único trabajo que puede escribir en el repositorio es el que deja ese borrador, y no compila nada.
- **El mismo código da el mismo archivo.** La fecha que queda dentro de los programas es la del último cambio (`SOURCE_DATE_EPOCH`, en `turnos.sh`).
- **Se firma dos veces:** primero los programas y el desinstalador, y después el instalador que los lleva adentro. El desinstalador nace al armar el instalador, así que `armar.sh` lo saca, y con `!uninstfinalize` lo devuelve firmado.
- **La clave no está acá.** La tiene SignPath, y cada firma la aprueba una persona. En GitHub solo hay un permiso para pedirla.
- **`pdfium.dll` va sin firma,** porque SignPath solo firma lo propio.
- **Por qué ahora:** el 28/12/2026 Defender confundió con un virus una versión de prueba que no estaba firmada. La firma no garantiza que no vuelva a pasar, pero ayuda.
- **Todos los programas dicen qué son, de quién y qué versión traen.** El 31/12/2026 Defender borró el `pidi-firma.exe` de la 1.4.1 (`Trojan:Win32/Wacatac.C!ml`, su modelo automático); no tenía empresa ni derechos de autor. `armar.sh` falla si falta alguno de los siete datos (`tools/identidad.py`).
- **El instalador va sin comprimir,** para que un antivirus vea los programas sin tener que sacarlos. En Fiu, hermano de Pidi, la alarma no volvió después de ese cambio, aunque no está probado que fuera la causa. La descarga pasa de 6,2 a 20,7 MB. Ninguna de las dos cosas reemplaza la firma.

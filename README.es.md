<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="arte/pidi-animado-fondo-oscuro.svg">
  <img src="arte/pidi-animado.svg" width="360" alt="Pidi">
</picture>

**Doble clic en una factura. Ya podés leer el total.**

Un lector de PDF sencillo para Windows, con una sola obsesión: que la página aparezca *ya*.

[![Rust](https://img.shields.io/badge/Rust-2024-FF4F2E?style=flat-square&labelColor=343840&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Windows 10 o posterior](https://img.shields.io/badge/Windows-10%20%7C%2011-FF4F2E?style=flat-square&labelColor=343840)](https://github.com/reiterstahl/pidi/releases/latest)
[![PDFium](https://img.shields.io/badge/Motor-PDFium-FF4F2E?style=flat-square&labelColor=343840)](https://pdfium.googlesource.com/pdfium/)
[![Win32](https://img.shields.io/badge/API-Win32-FF4F2E?style=flat-square&labelColor=343840)](https://github.com/microsoft/windows-rs)
[![Última versión](https://img.shields.io/github/v/release/reiterstahl/pidi?style=flat-square&label=Versi%C3%B3n&color=FF4F2E&labelColor=343840)](https://github.com/reiterstahl/pidi/releases/latest)
[![Licencia GPL-3.0](https://img.shields.io/badge/Licencia-GPL--3.0-FF4F2E?style=flat-square&labelColor=343840)](LICENSE)

Hermano de **[Zas](https://github.com/reiterstahl/zas)**, el visor de imágenes, y **[Mausi](https://github.com/reiterstahl/mausi)**, que mantiene el cursor a la misma altura entre monitores.

**[⬇ Descargar Pidi 1.6.0 para Windows (.exe, 20,7 MB)](https://github.com/reiterstahl/pidi/releases/download/v1.6.0/Instalar-Pidi-1.6.0.exe)**

**[Instalar desde la Microsoft Store](https://apps.microsoft.com/detail/9N5LNBW64Z6X)**

**[pidi.centeran.com](https://pidi.centeran.com/es/)** · [Versión portable](https://github.com/reiterstahl/pidi/releases/download/v1.6.0/Pidi-portable-1.6.0.zip)

[English](README.md) · **Español**

</div>

![Pidi mostrando un informe, en sus temas claro y oscuro](docs/img/pidi.png)

<div align="center"><sub>Captura hecha en Wine: la letra de la interfaz no es la que verás en Windows.</sub></div>

## La meta

**Hacer el lector de PDF más rápido del mundo.**

Es una meta, no una afirmación. Solo lo diremos cuando lo demuestre una [medición pública que cualquiera pueda repetir](docs/medicion.es.md). Esa herramienta ya es parte de este repositorio.

## Resultados

**Exploratorios.** Son pocas aperturas, en una sola PC. Todavía no es la comparación que queremos publicar.

Milisegundos desde que se lanza el lector hasta que la página se puede leer. Menos es mejor.

| Lector | Factura | Escaneo |
|---|---:|---:|
| **Pidi 1.0.0** | **37** | **59** |
| PDF-XChange 10.4 | 377 | 434 |
| SumatraPDF 3.6.1 portable | 428 | 517 |
| Edge 159 | 578 | 585 |
| Adobe Acrobat 26.1 | 621 | 647 |

Ryzen 9 9900X, 3840×2160 a 240 Hz, Windows 11, 27 de diciembre de 2026. Mediana de 15 aperturas, cada una con un proceso nuevo y el archivo ya en la caché de Windows; la primera queda fuera.

**Hay que leerlos con cuidado:** es una sola PC y son pocas corridas. Los programas que cambian cómo Windows dibuja las letras, como MacType, [atrasan a Pidi unos 20 ms](docs/resultados/2026-12-26-pidi-0.3.0-ryzen-9900x.md). Además, cada lector abrió con su tamaño de ventana y su zoom, y falta contrastar el detector con una grabación. Nosotros hacemos Pidi y nosotros hicimos la prueba. [Informe completo](docs/resultados/2026-12-27-pidi-1.0.0-ryzen-9900x.md) · [Todas las aperturas](docs/resultados/2026-12-27-pidi-1.0.0-ryzen-9900x.csv)

## La consigna

**Si no ayuda a leer la página, queda afuera.**

- Abrir, leer, buscar, copiar, ampliar, imprimir, guardar una copia, cerrar. Nada más.
- Sin edición, sin cuentas, sin nube. [Firmar](#firmar-documentos) es un complemento aparte: si no lo instalás, Pidi ni lo menciona.
- Tus documentos no salen de tu computadora. Pidi solo se conecta para [confirmar una firma digital](#firmas-digitales) o, si instalás el complemento, para [firmar](#firmar-documentos). Tampoco busca versiones nuevas por su cuenta: el último renglón del menú abre una página que te lo dice, y tu versión no sale del navegador.
- Nada puede demorar la primera página. Ni siquiera nuestro propio logo.

## Qué hace

- **Directo a la lectura:** la ventana aparece con la página ya dibujada, no vacía.
- **Legible desde el principio:** abre en la página entera o, si el texto quedaría muy chico, a todo el ancho.
- **Zoom:** de 5 % a 3200 %, hacia el cursor. La memoria no crece con el zoom: solo se dibuja lo que se ve.
- **A tu manera:** clic derecho para ver una hoja o dos, sueltas o continuas. Pidi lo recuerda.
- **Movimiento suave:** la rueda y las flechas deslizan las hojas en lugar de saltar. Se apaga con clic derecho.
- **Efecto de apertura, si lo querés:** la hoja crece desde donde hiciste doble clic. Viene apagado, porque lo primero es leer.
- **Buscar** con <kbd>B</kbd>, en todo el documento y mientras escribís. No importan las tildes ni las mayúsculas, y encuentra también lo que quedó cortado entre dos renglones.
- **Marcadores:** si el documento trae un índice, aparece al lado de la página. Si lo cerrás, Pidi lo recuerda. Con un clic vas a cada parte, y la que estás leyendo queda resaltada mientras avanzás.
- **Seguir enlaces** con un clic, también las direcciones web que solo están escritas en el texto. La esquina de la ventana dice a dónde lleva cada uno.
- **Seleccionar y copiar** con el ratón, incluso de una página a otra. Un doble clic elige la palabra; tres, el renglón. Al pegar en Word o en un correo se conservan la letra, el tamaño, las negritas, los colores y los enlaces.
- **Imprimir** con <kbd>P</kbd>, con el diálogo de Windows. Mientras sale, podés seguir leyendo.
- **Guardar como** con <kbd>Ctrl</kbd>+<kbd>S</kbd>: una copia exacta, con sus firmas y su contraseña, en la carpeta que elijas. El original no se toca, y Pidi nunca reemplaza un archivo que ya existe.
- **Documentos largos:** salta a cualquier página. El archivo se lee por partes, sin cargarlo entero.
- **Cualquier página:** tamaños distintos en un mismo documento, páginas giradas y formularios llenos.
- **Firmas digitales:** si el documento está firmado, una franja dice quién firmó y si cambió algo desde entonces, y un clic abre el certificado. [Qué significa cada color](#firmas-digitales).
- **Firmar, si querés:** con la firma digital de Costa Rica, en tarjeta o en el teléfono. [Es opcional](#firmar-documentos).
- **Contraseñas:** si el documento tiene una, Pidi la pide en la misma ventana. No la guarda.
- **Errores claros:** si un archivo no existe o está dañado, lo explica y permite abrir otro enseguida.
- **Claro u oscuro, en español o en inglés**, según Windows.
- **Teclado y lectores de pantalla:** la barra usa controles nativos de Windows.

Los documentos escaneados son imágenes: ahí no hay texto para buscar ni copiar, y Pidi lo avisa.

## Estado

**Versión 1.6.0**, para Windows 10 o posterior de 64 bits. Se ha probado en una PC con Windows 11, en Windows Server y en Wine.

Hay tres maneras de tenerlo:

- **[Microsoft Store](https://apps.microsoft.com/detail/9N5LNBW64Z6X)**: va firmado por Microsoft, se actualiza solo y ya incluye la [firma de documentos](#firmar-documentos). Las versiones nuevas pueden llegar unos días después que acá, porque Microsoft las revisa.
- **[Instalador](https://github.com/reiterstahl/pidi/releases/download/v1.6.0/Instalar-Pidi-1.6.0.exe)**: solo para tu usuario, sin permisos de administrador. Pidi aparece en «Abrir con», y tu lector predeterminado no cambia hasta que vos lo elijas: al terminar de instalar, o después con clic derecho. Una casilla, sin marcar, agrega la [firma de documentos](#firmar-documentos).
- **[Versión portable](https://github.com/reiterstahl/pidi/releases/download/v1.6.0/Pidi-portable-1.6.0.zip)**: descomprimí la carpeta completa y soltá un PDF sobre `pidi.exe`. Trae también el medidor. No incluye la firma.

El instalador y la versión portable están en [Releases](https://github.com/reiterstahl/pidi/releases). No tienen firma digital, así que SmartScreen puede mostrar una advertencia: «Más información» y luego «Ejecutar de todas formas».

## Controles

| Para | Teclado | Ratón |
|---|---|---|
| Bajar / subir y, al llegar al borde, cambiar de página | <kbd>Espacio</kbd> / <kbd>Mayús</kbd>+<kbd>Espacio</kbd>, <kbd>AvPág</kbd> / <kbd>RePág</kbd>, <kbd>↓</kbd> / <kbd>↑</kbd> | Rueda |
| Página siguiente / anterior | <kbd>→</kbd> / <kbd>←</kbd> | Botones <kbd>›</kbd> <kbd>‹</kbd> |
| Primera / última página | <kbd>Inicio</kbd> / <kbd>Fin</kbd> | |
| Ir a una página | <kbd>Ctrl</kbd>+<kbd>G</kbd>, número, <kbd>Enter</kbd> | Clic en el número de página |
| Buscar / resultado siguiente / anterior | <kbd>B</kbd>, <kbd>Ctrl</kbd>+<kbd>B</kbd> o <kbd>Ctrl</kbd>+<kbd>F</kbd> / <kbd>F3</kbd> / <kbd>Mayús</kbd>+<kbd>F3</kbd> | Botón Buscar |
| Mostrar o esconder los marcadores, si hay | <kbd>M</kbd> o <kbd>Ctrl</kbd>+<kbd>M</kbd> | Botón Marcadores |
| Moverse por los marcadores / abrir o cerrar una parte / ir | <kbd>↑</kbd> <kbd>↓</kbd> / <kbd>→</kbd> <kbd>←</kbd> / <kbd>Enter</kbd> | Clic en el título o en su flechita |
| Copiar | <kbd>Ctrl</kbd>+<kbd>C</kbd> | Arrastrar sobre el texto y clic derecho |
| Seleccionar todo | <kbd>Ctrl</kbd>+<kbd>A</kbd> | Clic derecho |
| Zoom | <kbd>+</kbd> <kbd>-</kbd> | <kbd>Ctrl</kbd>+rueda |
| Página entera / tamaño real / todo el ancho | <kbd>0</kbd> / <kbd>1</kbd> / <kbd>2</kbd> | Botones Página y Ancho |
| Moverse por una página más grande que la ventana | <kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd> | Arrastrar con la mano donde no hay texto, o con el botón del medio en cualquier lado |
| Elegir cómo se ven las hojas, el movimiento suave y el efecto de apertura | <kbd>Mayús</kbd>+<kbd>F10</kbd> | Clic derecho |
| Imprimir | <kbd>P</kbd> o <kbd>Ctrl</kbd>+<kbd>P</kbd> | Clic derecho |
| Guardar una copia en otra carpeta | <kbd>Ctrl</kbd>+<kbd>S</kbd> | Botón Guardar |
| Firmar, si lo instalaste | <kbd>F</kbd> | Botón Firmar |
| Abrir otro documento | <kbd>Ctrl</kbd>+<kbd>O</kbd> | Soltarlo sobre la ventana |
| Recorrer la barra | <kbd>Tab</kbd> | |
| Cerrar | <kbd>Ctrl</kbd>+<kbd>W</kbd> | |

Estas son las teclas con Pidi en español. En inglés las letras siguen a las palabras: **F** busca (*find*), **B** muestra los marcadores (*bookmarks*) y **S** firma (*sign*). Las de <kbd>Ctrl</kbd> que usan todos los programas valen en los dos.

## Firmas digitales

Un documento sin firma no muestra nada. Si trae una, Pidi la comprueba después de mostrar la página:

| Franja | Qué significa |
|---|---|
| **Verde** | Lo firmado no cambió, y Windows confía en quien emitió el certificado |
| **Neutro** | Todavía se está comprobando |
| **Ámbar** | Hay una firma, pero algo no se pudo confirmar: la identidad, si el certificado estaba vigente, o qué se agregó después de firmar |
| **Rojo** | El documento cambió después de la firma, o el certificado fue anulado |

- **Un clic en la franja** muestra el certificado en la ventana de Windows: quién lo emitió, su vigencia y la cadena que lo respalda. Si firmaron varios, elegís de quién.
- **Se confirma en línea.** Pidi le pide a Windows que averigüe si el certificado fue anulado. Sin conexión, la franja sigue en verde y aclara que no se pudo confirmar.
- **Qué se comparte:** quien emitió el certificado puede ver tu dirección IP y qué certificado se consultó. Nunca el documento.
- **A quién no se consulta:** si Windows no reconoce a quien emitió el certificado, solo se le pide a Microsoft su lista de autoridades. Las direcciones que trae ese certificado no se visitan: un PDF no puede usar su firma para avisar que lo abriste.
- **Un certificado anulado o vencido** no invalida lo que se firmó antes, si un sello de tiempo confiable lo prueba.
- **Las firmas de largo plazo** llevan detrás certificados, listas de anulados y un sello de tiempo. Pidi los reconoce y la franja sigue en verde. Si se agregó cualquier otra cosa, sale en ámbar.
- Solo cuentan las firmas digitales. La imagen de una firma no prueba nada, y Pidi no la señala.

## Firmar documentos

Es un complemento optativo, para quien tiene la firma digital de Costa Rica. Se elige al instalar; para agregarlo o quitarlo después, abrí el instalador otra vez. En la versión de la Microsoft Store se prende y se apaga desde el menú. No hace falta instalar nada más de Pidi ni de [eSign](https://github.com/reiterstahl/esign): el motor de eSign ya viene adentro.

1. Apretá **Firmar** en la barra.
2. Elegí **tarjeta** o **teléfono**, el diseño del aviso (hay doce, o el tuyo), y arrastralo a su lugar.
3. Apretá **Firmar aquí**. Con la tarjeta, escribí tu PIN; con el teléfono, aprobá la firma en GAUDI.

- **Se guarda una copia firmada.** El original no se toca.
- **Qué necesitás:** con tarjeta, el lector y los programas de Firma Digital que ya usás; con el teléfono, el Agente GAUDI del Banco Central.
- **El PIN** va directo a la tarjeta. No se guarda, y Pidi no lo repite por su cuenta.
- **Qué se comparte:** con la tarjeta, se piden por Internet el sello de tiempo y el estado del certificado, pero el documento no sale de tu computadora. Con el teléfono, la copia se le entrega al Agente GAUDI, que es quien hace la firma.
- **Tu firma de puño y letra:** dibujala con el ratón, el lápiz o el dedo, subí una imagen o escribila. Es solo el dibujo del aviso: lo que vale es la firma digital, y el nombre, la cédula y la fecha salen siempre de ella.
- **Qué recuerda:** tu identificación, tu nombre, el último diseño y tu firma de puño y letra, si la cargaste, solo en tu usuario de Windows. Se borra al quitar el complemento.
- **Documentos con contraseña:** Pidi no la vuelve a pedir, y la copia firmada la conserva. Si quien protegió el documento no permite cambios, no se puede firmar.
- **Lo que todavía no puede:** firmar con el teléfono un documento que tiene contraseña o que ya está firmado. Con la tarjeta, sí.

## Cómo está hecho para ser rápido

Son decisiones de diseño. Falta medir cuánto aporta cada una.

1. **Todo empieza a la vez.** PDFium carga y abre el documento mientras se crea la ventana.
2. **El primer cuadro no espera a la tarjeta gráfica.** Se pinta con GDI.
3. **La ventana nunca se traba.** PDFium trabaja en su propio hilo y la ventana no lo espera.
4. **Sin cola.** Solo importa el último pedido. Una página que ya dejaste se abandona a la mitad.
5. **Lo que no es leer viene después.** El primer cuadro trae la barra dibujada, pero sus botones se crean cuando ya salió. Pasar al frente, que en Windows es lento, también espera.
6. **No pide lo que no necesita.** PDFium pregunta por todas las fuentes instaladas antes de la primera página. Pidi lo evita, salvo que el documento nombre una poco común.
7. **La ventana se prepara tapada.** Cuando llega la página, solo falta pintarla.
8. **Al cambiar de tamaño, primero se dibuja.** La ventana crece cuando la página nítida ya está lista.

## Política de firma de código

Las versiones todavía no están firmadas. La [política de firma de código](docs/firma-de-codigo.es.md) explica quién las aprueba, qué se va a firmar y cómo se compila cada versión desde este repositorio.

## Seguridad y privacidad

- Usa un PDFium compilado sin V8 ni XFA: el JavaScript de un PDF no tiene con qué ejecutarse.
- Un documento sin firma no provoca ninguna conexión. Con firma, se consulta [solo lo necesario](#firmas-digitales).
- Un documento no puede abrir nada por su cuenta. Un enlace se abre solo si le hacés clic, solo si es una página web, un correo u otra página del mismo documento, y Pidi muestra antes a dónde lleva.
- Pidi nunca escribe en tus documentos. Al firmar se guarda una copia.
- Una contraseña queda solo en memoria, y solo mientras el documento está abierto.
- Si el autor no permite copiar o imprimir, Pidi lo respeta.
- El registro de tiempos es opcional y nunca incluye la ruta ni el contenido de un documento.
- La [política de privacidad](docs/privacidad.es.md) enumera cada conexión y todo lo que Pidi recuerda.

PDFium sigue leyendo archivos ajenos dentro del proceso de Pidi. Aislarlo es [una decisión abierta](docs/decisiones.md).

## Cómo lo probamos

| Prueba | Qué comprueba | Resultado |
|---|---|---|
| Documentos de muestra | Factura, escaneo, gráficos, 800 páginas, siete tamaños con rotaciones, formulario, archivos dañados y protegidos | Pasa |
| Ráfagas | Decenas de cambios seguidos de página y de documento: siempre queda el último | Pasa |
| Fuentes | Con la lista de fuentes de Windows y sin ella, las páginas salen idénticas, píxel por píxel | Pasa en Wine |
| Firmas | Dieciséis documentos: válidos, de largo plazo, alterados, falsificados, con agregados, vencidos, anulados y de una autoridad desconocida | Pasa en Windows Server |
| Documentos hostiles | Páginas de medidas absurdas, cientos de miles de enlaces, miles de páginas con el mismo texto, índices que vuelven sobre sí mismos, un archivo que cambia antes de imprimirse: Pidi siempre responde, y abre el siguiente | Pasa |
| Cambios disfrazados | Más de veinte maneras de cambiar un documento firmado y hacerlo pasar por un sello: ninguna sale en verde | Pasa |
| Consulta en línea | Con un emisor de prueba en la misma computadora: vigente, anulado, lento y sin respuesta. A una autoridad desconocida no se le pide nada | Pasa en Windows Server. Falta comprobar que se actualice la lista de autoridades |
| Como una persona, en Wine | Abre rutas con espacios y Unicode, navega, amplía, busca, selecciona y copia, escribe contraseñas, se recupera de errores, cambia la presentación, arrastra y se usa solo con el teclado | Pasa |
| Texto | Las letras están donde se ven, también en páginas giradas. Busca en 800 páginas sin demorar la lectura, y copia el documento entero | Pasa |
| Impresión | Imprime de verdad a un PDF y lo compara con el original: factura, formulario lleno, documento con contraseña, y hojas de distinto tamaño y giradas | Pasa en Windows Server. También probada en papel |
| Parpadeos | Graba cada cuadro de la pantalla al abrir: ninguno a medio dibujar | Pasa en 54 aperturas en Windows 11. En Windows Server sin tarjeta gráfica, unas 6 de cada 100 muestran uno, igual que la 0.3.1 |
| Movimiento suave | Mide cada cuánto sale un cuadro al girar la rueda, a 4K y 240 Hz | Mediana de 4,2 ms, uno por cada cuadro de la pantalla |
| Firmar | Con una tarjeta y un GAUDI de mentira: los doce diseños, la firma de puño y letra, PIN equivocado, cancelar, firmar dos veces y documentos con contraseña. Otro programa, pyHanko, valida lo firmado | Pasa en Linux, en Wine y en Windows Server. También probado con una tarjeta y un teléfono de verdad |
| Instalador | Instala, abre un PDF por su tipo, agrega y quita la firma, actualiza con Pidi abierto y desinstala sin dejar rastro ni tocar a otros lectores | Pasa en Wine y en Windows Server |
| El propio medidor | Reconoce los documentos de muestra en cinco niveles de zoom y rechaza una vista previa borrosa o una página sin texto | Pasa |
| Windows real | Abre, navega, amplía, maximiza y cierra en Windows 11, a 4K y con escala de 150 % | Pasa |

## Tecnologías

| Tecnología | Para qué se usa |
|---|---|
| [Rust](https://www.rust-lang.org) | Todo el programa, compilado a código nativo, sin runtime ni framework de interfaz |
| [PDFium](https://pdfium.googlesource.com/pdfium/) | Lee y dibuja el PDF. Es el motor de Chrome |
| [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) | Su biblioteca compilada, en una versión fija y con SHA-256 comprobado |
| [windows-rs](https://github.com/microsoft/windows-rs) | Acceso directo a la API de Windows |
| Win32 y GDI | Ventana, barra y dibujo |
| AppKit, Core Animation y PDFKit, con [objc2](https://github.com/madsmtm/objc2) | En macOS: ventana, dibujo e impresión |
| CryptoAPI de Windows | Comprobar firmas digitales |
| Direct3D 11 y Desktop Duplication | Con lo que el medidor mira la pantalla |
| [NSIS](https://nsis.sourceforge.io) | Instalador |
| Docker, MinGW-w64 y Wine | Compilar y probar para Windows desde Linux |

## Estructura

| Carpeta | Contenido |
|---|---|
| `crates/nucleo` | Núcleo: PDFium, su hilo de trabajo, el encuadre de la página y los textos. No depende del sistema operativo |
| `crates/pidi` | El lector para Windows |
| `crates/mac` | El lector para macOS, en preparación |
| `crates/medidor` | La herramienta de medición |
| `complementos` | Lo optativo, que se compila aparte: la firma digital de Costa Rica, con el motor de [eSign](https://github.com/reiterstahl/esign) |
| `muestras` | PDF de prueba, inventados y redistribuibles |
| `instalador` | Guion del instalador |
| `arte` | Logo, icono y animación |
| `tools` | Compilación y pruebas |
| `docs` | [Cómo se mide](docs/medicion.es.md), [decisiones](docs/decisiones.md) y [traspaso técnico](docs/handoff-codex.md) |

## Compilar

Solo hacen falta Linux y Docker:

```bash
tools/compilar.sh --pruebas   # pruebas, clippy y compilación; deja todo en dist/
tools/probar-wine.sh          # usa el lector, el instalador y el medidor en Wine y guarda capturas
tools/probar-exe.sh           # corre en Wine las pruebas compiladas para Windows
tools/muestras.sh             # vuelve a generar los PDF de prueba
tools/firmas.sh               # vuelve a generar los PDF firmados, con certificados nuevos
```

`tools/pdfium.sh` baja PDFium la primera vez. La versión portable ya lo incluye: Pidi no descarga nada al abrirse.

La versión para macOS se arma en una Mac, con `tools/mac/empaquetar.sh --repartir`.

## Hoja de ruta

- [x] Prototipo: abrir, navegar y ampliar
- [x] Medidor y documentos de muestra
- [x] Primeras pruebas en un Windows real
- [x] Reconocer documentos firmados
- [x] Hojas continuas, de a dos, e imprimir
- [ ] Primera comparación completa, con ventanas alineadas
- [x] Contraseñas
- [x] Buscar y seleccionar texto
- [x] Interfaz en inglés
- [x] Lector predeterminado
- [x] Seguir enlaces
- [x] Marcadores
- [x] Firmar con la firma digital de Costa Rica, como complemento
- [x] Firmar los PDF con contraseña
- [x] Tu firma de puño y letra en el aviso
- [x] Copiar el texto con su formato
- [ ] Versión para macOS (en preparación)

## Licencia

Pidi es software libre bajo la [GPL-3.0](LICENSE): podés usarlo, estudiarlo, compartirlo y modificarlo. Si distribuís tu propia versión, tenés que compartir su código con la misma licencia.

PDFium y las demás bibliotecas conservan las suyas, incluidas en la carpeta `licencias` de la versión portable y en el `LICENCIAS.txt` del instalador.

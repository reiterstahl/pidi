# Cómo abrir PDF de origen desconocido

Revisión defensiva de [6fa5712](https://github.com/reiterstahl/pidi/tree/6fa5712d825eb7624a73a55f649476a5ed275d29) para Windows x64. Las medidas que siguen son propuestas. Este documento no cambia el ejecutable.

**Aislar PDFium antes de entregarle el primer byte y limitar sus permisos y recursos.** La extensión, la cabecera y una firma válida no garantizan que sea seguro interpretar un PDF. Conviene descartar entradas incompatibles con unas pocas operaciones sobre el archivo y contener el trabajo que solo se puede evaluar al interpretarlo. Un segundo intérprete en la ventana agregaría trabajo al arranque y también tendría que procesar datos ajenos.

## Qué conservar

- [La descarga de PDFium](../tools/pdfium.sh) fija la versión 8230 y verifica el SHA-256 del paquete. Se eligió la variante sin V8 ni XFA. [Los enlaces con la biblioteca](../crates/nucleo/src/pdfium.rs) dejan en nulo las acciones del formulario y restringen a System32 la búsqueda de dependencias en Windows.
- [El lector](../crates/nucleo/src/archivo.rs) lee por partes y guarda hasta 64 bloques de 64 KiB. [El motor](../crates/nucleo/src/motor.rs) rechaza archivos vacíos y largos que no caben en `c_ulong`, conserva hasta seis páginas interpretadas por documento y permite cancelar el dibujo progresivo.
- [El trabajador](../crates/nucleo/src/trabajador.rs) reemplaza pedidos pendientes y usa turnos. [Las pruebas de documentos](../crates/nucleo/tests/documentos.rs) ya comprueban que se puede abrir otro después de un error. Ese es el comportamiento a mantener si se agota un recurso o se pierde el proceso.

## Orden de integración

| Prioridad | Cambio revisable | Resultado para la persona |
| --- | --- | --- |
| P0 | Separar el motor y limitarlo desde el inicio | Si el motor deja de responder, se puede cerrar el documento y abrir otro. |
| P0 | Validar el archivo y acotar los datos que cruzan entre Rust, PDFium y la ventana | Un exceso tiene un error específico y la ventana conserva memoria para responder. |
| P1 | Vincular vista, impresión y firma a los mismos bytes | Si hay dudas sobre la edición, se pide revisarla antes de continuar. |
| P1 | Reservar enlaces, red y firma para acciones autorizadas | Leer un documento tiene efectos externos previsibles. |
| Continua | Revisar dependencias y repetir las pruebas al publicar | Cada versión deja constancia de qué motor se probó. |

P0 indica por dónde empezar. No asigna gravedad a una vulnerabilidad demostrada. Las validaciones del segundo cambio se pueden integrar mientras se prepara el primero.

## 1. Aislar el motor antes de abrir

Hoy [`ventana::ejecutar`](../crates/pidi/src/ventana.rs) crea un `Trabajador`. Su hilo llama a `Motor::cargar` y después a `Motor::abrir`. La ventana puede seguir atendiendo mensajes, pero comparte memoria y permisos con PDFium. La cancelación progresiva necesita que el motor devuelva el control.

**Propuesta para Windows**

1. Conservar la interfaz de `Trabajador` de cara a la ventana. Iniciar un proceso por documento en paralelo con la creación de la ventana. Probar [AppContainer](https://learn.microsoft.com/en-us/windows/win32/secauthz/appcontainer-isolation) sin capacidades de red ni acceso general a documentos. Darle acceso de lectura y ejecución a los componentes necesarios. Comprobar la carga de la DLL y las fuentes tanto en la instalación por usuario como en la versión portable.
2. Crear al hijo suspendido y, antes de reanudarlo, asignarlo a un [Job Object](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects) con [tope de memoria comprometida](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_extended_limit_information), un proceso activo y cierre al soltar el último identificador del trabajo. El supervisor conserva ese identificador. Los permisos los restringe AppContainer. Si falla la preparación, terminar el hijo suspendido, explicar el error y permitir otro intento sin abrir dentro de la ventana. El [medidor](../crates/medidor/src/proceso.rs) ya utiliza un trabajo para todo el árbol. Probar también con los dos trabajos anidados.
3. La ventana abre el archivo. Pasar al hijo solo acceso de lectura a ese archivo y el canal privado de comunicación. Usar una [lista explícita de identificadores heredados](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute) si se heredan al crear el proceso. La clave viaja por el canal, fuera de argumentos e informes. El hijo usa `Motor::abrir_archivo`.
4. Tratar las respuestas como datos externos. Definir versión, tipo, longitud máxima por mensaje, documento y turno. El turno cambia también al navegar. Rechazar respuestas de otro documento aunque coincida la página. Validar longitudes antes de reservar, acotar los bytes pendientes y descartar trabajo viejo. Para los píxeles, comprobar que la pieza corresponde al pedido y que sus dimensiones, bytes por fila y longitud concuerdan. Si se usa memoria compartida, validar una copia estable de los metadatos y mantener fijo el tamaño de la región.
5. El supervisor mide tiempo transcurrido por operación, incluso mientras el hijo no responde. Al cancelar, dar un plazo breve para salir y luego terminar el trabajo si hace falta. Descartar mensajes, imágenes y estado de firma de esa sesión. Sin reintento automático del mismo archivo.

**Límites de esta separación.** `Respuesta::Firmas` lleva hoy un `File` y `Impresion` usa una impresora con un contexto gráfico de Windows. Evitar serializar esos objetos. El supervisor conserva el archivo original. Un verificador independiente y con recursos limitados debe obtener del archivo la lista completa de firmas, comprobarlas y decidir la confianza. Mantener también el análisis de anexos fuera de la ventana. El motor de dibujo nunca decide el color de la franja. Mantener la impresión bajo control de la ventana y probar el envío de páginas en bandas acotadas, midiendo nitidez, formularios y tamaño de la cola frente a la impresión actual. El complemento de firma y el PIN quedan fuera del motor.

**Prueba de aceptación.** Usar un hijo de prueba que se detiene, otro que termina y otro que responde tarde. En los tres casos abrir después `factura.pdf`, sin restos de la sesión anterior ni procesos huérfanos. En Windows real comprobar con archivos de prueba que el hijo puede leer el elegido, carece de escritura sobre él y no puede leer un documento privado ajeno ni iniciar una conexión. Verificar también el error al fallar la creación del aislamiento.

## 2. Rechazar pronto y limitar el trabajo acumulado

**Entrada común.** Hacer pasar la línea de comandos, el diálogo, el arrastre y las reaperturas por la misma política. Antes de abrir una ruta, separar archivos locales, rutas remotas y dispositivos. Rechazar dispositivos y pedir autorización antes de acceder a una ubicación de red si se ofrece un modo local. Incluir unidades de red asignadas y redirecciones en las pruebas. Un filtro de prefijos por sí solo no garantiza que la operación sea local.

En `Motor::abrir_archivo`, propagar el error de metadatos, exigir un archivo regular apto para lectura por posición y validar el largo sobre ese mismo archivo. Conservar los errores existentes de vacío, permisos y tamaño. En [`archivo::pedir`](../crates/nucleo/src/archivo.rs), comprobar el intervalo con suma verificada antes de leer. El [contrato de PDFium](https://pdfium.googlesource.com/pdfium/+/refs/heads/main/public/fpdfview.h) ya promete un bloque válido. Repetir la comprobación como defensa adicional y devolver cero ante error. Evitar recorrer todo el PDF para decidir si se abre.

**Durante la lectura.** Validar el recuento de páginas al conectar el documento, antes de dimensionar estructuras por página. Distinguir la memoria viva del trabajo total. Devolver los bytes de memoria al soltar cada reserva. Mantener un contador aparte para el trabajo ya realizado durante una operación, incluso si se liberaron sus búferes.

| Lugar | Control propuesto | Al alcanzar el límite |
| --- | --- | --- |
| [`Documento::tamano`, `interpretar` y `destino_de`](../crates/nucleo/src/motor.rs) | Un único validador de medidas finitas y positivas. Comprobar la escala, los desplazamientos y las conversiones a enteros antes de usarlos en [la vista](../crates/nucleo/src/vista.rs). | Omitir un destino inválido o devolver `Fallo::Pagina` y permitir navegar. |
| `dibujar_una_vez` y recepción de `Mapa` | Acotar bytes por pieza y suma de piezas en tránsito, visibles y en caché. Usar operaciones verificadas y [reservas que devuelven error](https://doc.rust-lang.org/std/vec/struct.Vec.html#method.try_reserve_exact). | Quitar primero el dibujo fuera de pantalla, subdividir la pieza visible o informar el error. |
| `leer_texto`, `enlaces_puestos` y `enlaces_escritos` | Contar caracteres, anotaciones examinadas, rectángulos y bytes de direcciones por página. Compartir el cupo entre enlaces escritos y anotados. | Mantener la imagen y avisar si el texto o los enlaces quedaron incompletos. |
| `Recordado::con`, `Buscando` y `Copiando` | Sustituir el vector de una entrada por página por una caché dispersa con tope de entradas y bytes. Limitar coincidencias y tamaño final de la copia, incluida su conversión a UTF-16. | Distinguir búsqueda incompleta de cero resultados. Conservar el portapapeles anterior si se cancela. |
| `Documento::firmas` y [`anexos.rs`](../crates/nucleo/src/anexos.rs) | Acotar cantidad y bytes totales de firmas, certificados, objetos visitados y bytes descomprimidos. Conservar los topes actuales de 256 MiB de entrada al análisis de anexos y 64 MiB por flujo descomprimido. | Marcar la comprobación incompleta como `Estado::NoComprobable`. Preservar cualquier evidencia ya confirmada de alteración o revocación. |

Para las funciones de PDFium que primero informan el tamaño y luego escriben, comprobar las unidades de cada API, el cupo antes de reservar y el resultado de la segunda llamada. Descartar respuestas parciales. Usar guardas de Rust para cerrar los recursos de PDFium también en las nuevas salidas por error.

### Ejemplo de cálculo para una pieza BGRX

El llamador pasa el menor de los bytes disponibles y el máximo por pieza. Una pieza vacía se omite antes de llamar a PDFium. El ejemplo solo calcula el tamaño. Al integrarlo, descontar el cupo, pedir los bytes con `Vec::try_reserve_exact` y luego inicializarlos. Devolver el cupo tanto si falla la reserva como al liberar el mapa.

```rust
fn medidas_bgrx(ancho: i32, alto: i32, disponibles: usize) -> Option<(i32, usize)> {
    if ancho <= 0 || alto <= 0 {
        return None;
    }
    let fila = ancho.checked_mul(4)?;
    let bytes = usize::try_from(fila).ok()?.checked_mul(usize::try_from(alto).ok()?)?;
    (bytes <= disponibles).then_some((fila, bytes))
}

assert_eq!(medidas_bgrx(3, 2, 24), Some((12, 24)));
assert_eq!(medidas_bgrx(3, 2, 23), None);
assert_eq!(medidas_bgrx(0, 2, 24), None);
assert_eq!(medidas_bgrx(3, -1, 24), None);
assert_eq!(medidas_bgrx(i32::MAX, 1, usize::MAX), None);
```

**Prueba de aceptación.** Inyectar cupos pequeños en pruebas, con casos justo debajo, en el límite y por encima. Usar dos piezas que caben por separado y comprobar que juntas respetan el tope y que cancelar devuelve el espacio. Repetir con la búsqueda y la comprobación de firmas. Verificar que un documento nuevo recupera el cupo completo.

## 3. Imprimir y firmar lo que se leyó

[`Edicion`](../crates/nucleo/src/complemento.rs) conserva largo y fecha de modificación. [El complemento](../complementos/firma/src/firma.rs) vuelve a abrir la ruta, compara la edición y trabaja sobre los bytes leídos. `Saliendo::nueva` también abre por ruta para imprimir. El objetivo es mantener la identidad del contenido aunque cambie lo que hay en esa ubicación.

- Evaluar una apertura de solo lectura con [`share_mode(FILE_SHARE_READ)`](https://doc.rust-lang.org/std/os/windows/fs/trait.OpenOptionsExt.html) en Windows. Mantener ese archivo abierto mientras se lee y hasta terminar las operaciones autorizadas. Medir el efecto sobre editores, carpetas sincronizadas y unidades compartidas, porque restringe escritura y reemplazo.
- Derivar la lectura de impresión y firma del archivo que conserva el supervisor. Asegurar lecturas independientes o sincronizadas si comparten posición. Si no se puede garantizar estabilidad, preparar una copia privada y acotada, volver a mostrarla y pedir conformidad antes de firmar o imprimir. Una copia creada al final necesita esa revisión aunque coincidan largo y fecha.
- Aplicar un límite propio al tamaño que admite el complemento antes de cargar la copia completa y durante la lectura. Considerar también sus copias en memoria. Informar el problema antes de pedir el PIN o iniciar la operación en el teléfono.

**Prueba de aceptación.** Con dos documentos de prueba, comprobar que al cambiar la ruta entre lectura y acción la salida conserva la edición vista o se cancela y se pide revisar. Verificar que el original queda intacto y que un trabajo autorizado de impresión puede terminar después de cambiar de documento.

## 4. Controlar los efectos fuera del lector

**Enlaces.** [`Destino::web`](../crates/nucleo/src/texto.rs) ya limita la longitud, filtra caracteres de control y acepta web y correo. Conservar la decisión en la ventana incluso si el hijo entrega un destino. Analizar la URL completa con un [analizador de URL](https://docs.rs/url/latest/url/struct.Url.html), exigir un servidor para HTTP y HTTPS, excluir credenciales y mostrar el dominio inequívoco. Aplicar el tope también al resultado normalizado. Usar esa misma cadena para la vista previa y para [abrirla en Windows](../crates/pidi/src/dinamico.rs). Evaluar confirmación al salir por primera vez hacia cada dominio por documento. Tratar el correo aparte, con destinatario visible y confirmación antes de abrir el cliente.

**Firmas.** [La verificación de Windows](../crates/pidi/src/firmas.rs) ya comienza localmente y distingue consultas a autoridades y a emisores. Ofrecer un modo estrictamente local que termine tras la pasada sin red, conservando las [restricciones de caché de Windows](https://learn.microsoft.com/en-us/windows/win32/api/wincrypt/nf-wincrypt-certgetcertificatechain) también para la revocación. Permitir la consulta en línea mediante una acción explícita. Distinguir en la franja la integridad comprobada de la revocación pendiente. Si se adopta este cambio, actualizar los dos README y los textos en ambos idiomas. Cancelar trabajo obsoleto y acotar el tiempo del conjunto de certificados.

**Prueba de aceptación.** Sustituir el lanzador externo por un doble de prueba. Abrir, pasar el cursor y cancelar deben producir cero lanzamientos. Un clic confirmado debe entregar exactamente el destino mostrado. Con las muestras y la autoridad local de prueba en Windows, comprobar que el modo local no hace solicitudes de verificación, que la verificación en línea requiere la acción prevista y que una respuesta tardía nunca modifica la franja de otro PDF.

## 5. Comprobar cada entrega

- Al actualizar PDFium, registrar versión, procedencia y huellas por plataforma. Contrastar las declaraciones en `pdfium.rs` con los encabezados del paquete fijado, incluidas las estructuras parciales y las unidades de longitud. Comprobar qué DLL se empaquetó en instalador y portable. Revisar también los avisos de dependencias de [la aplicación](../Cargo.lock) y [los complementos](../complementos/Cargo.lock). La revisión de PDFium se hace por separado porque se descarga fuera de Cargo.
- Ejecutar [Pruebas](../.github/workflows/pruebas.yml) y [Windows](../.github/workflows/windows.yml). Para medir el aislamiento, comparar la base y la candidata en la misma PC con `medidor.exe --completo --detalle` según [el método del proyecto](medicion.es.md). Registrar mediana, P95 hasta la primera página legible, fallos y máximo de memoria privada del árbol de procesos. Separar la primera corrida. Incluir además equipos con poca memoria y pantallas de alta densidad al calibrar los topes. Registrar máximos por operación con documentos legítimos grandes, añadir margen y repetir las pruebas con esos límites. No usar la demora para destapar la ventana como plazo de cancelación.
- Conservar en informes únicamente etapa, motivo, duración y contadores. Excluir contenido, rutas, direcciones, claves y PIN. Usar las muestras del repositorio en CI.

### Qué se verificó en esta revisión

En Linux x64 con Rust 1.101.0 y PDFium 8230 pasaron 34 pruebas unitarias y 16 de integración de `pidi-nucleo`. Se comprobaron las dos listas de huellas de las muestras. Para repetir desde la raíz del repositorio se necesita Rust y acceso a la descarga fijada de PDFium.

```sh
(cd muestras && sha256sum -c HUELLAS.txt)
(cd muestras/firmas && sha256sum -c ../HUELLAS-firmas.txt)
bash tools/pdfium.sh linux-x64
cargo test --locked -p pidi-nucleo
rustdoc --edition 2024 --test docs/seguridad-pdf.md
```

Como referencia, [Pruebas en la base](https://github.com/reiterstahl/pidi/actions/runs/52182331813) y [Windows en el mismo árbol de archivos](https://github.com/reiterstahl/pidi/actions/runs/52180372087) ya habían pasado. Las pruebas existentes describen el comportamiento de partida. Quedan pendientes la implementación y las pruebas de aceptación de las medidas propuestas. La revisión cubrió el código que controla la apertura y las operaciones relacionadas. No abarcó el interior de PDFium, los proveedores externos de firma ni una evaluación independiente de sus binarios.

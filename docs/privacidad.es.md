# Política de privacidad

[English](privacy.md)

Pidi no tiene cuentas, telemetría, anuncios ni informes de fallas. No les manda nada sobre vos ni sobre tus documentos a sus autores, que tampoco tienen un servidor donde recibirlo.

## Cuándo se conecta

| Cuándo | Qué sale, y hacia quién |
|---|---|
| Abrís un documento sin firma | Nada |
| Abrís un documento con firma digital | Windows le pregunta a quien emitió el certificado si fue anulado. El emisor puede ver tu dirección IP y qué certificado se consultó, nunca el documento. Si Windows no reconoce al emisor, solo se consulta a Microsoft por su lista de autoridades |
| Hacés clic en un enlace del documento | Lo abre tu navegador. Pidi muestra antes la dirección |
| Elegís «Cómo instalar los certificados de Costa Rica», en una firma que los necesita | Tu navegador abre `www.soportefirmadigital.com`. Pidi no le dice qué documento tenés abierto |
| Hacés clic en la versión, en el menú | Tu navegador abre `pidi.centeran.com`. El número de tu versión no sale del navegador. Si Pidi vino de la Microsoft Store, se abre la Store |

No hay ninguna otra conexión. Pidi no busca versiones nuevas por su cuenta. Si lo instalaste desde la Microsoft Store, la Store lo descarga y lo actualiza, y lo que ella registra lo cubre la política de Microsoft.

## El complemento para firmar

Es opcional. En el instalador viene sin marcar, y con la Microsoft Store se activa en el menú: solo viene encendido si la región de tu Windows es Costa Rica. Pidi mira esa región en tu computadora y no se la manda a nadie. El complemento solo se conecta cuando firmás:

- **Con tarjeta:** el servicio de sellos de tiempo del Banco Central de Costa Rica (`tsa.sinpe.fi.cr`) recibe una huella (hash) de la firma, no el documento. El estado del certificado se le consulta a quien lo emitió. Tu PIN va directo a la tarjeta y nunca se guarda.
- **Con el teléfono:** se le entrega una copia del documento al Agente GAUDI, el programa del Banco Central que ya tenés instalado. Lo que hace desde ahí lo cubren las condiciones del Banco Central.

## Qué queda en tu computadora

- **Las preferencias de Pidi,** como la presentación de las páginas, en tu usuario de Windows (`HKCU\Software\Pidi`).
- **Con el complemento,** tu nombre, el tipo y número de tu identificación, el último diseño y si usaste tarjeta o teléfono, en `HKCU\Software\Pidi\Firma`.
- **Si cargás tu firma manuscrita,** su imagen y cómo la acomodaste, en `%LOCALAPPDATA%\Pidi\Firma`. La imagen se guarda sin los datos que traiga la foto, como el lugar o la fecha. Se borra con **Quitar mi firma**. En cada documento que firmes con ella, la imagen va en la copia firmada.
- **Al firmar con el teléfono,** una copia temporal en `%LOCALAPPDATA%\Pidi\GAUDI`. Se borra al terminar. Si cancelás, puede quedar un día.

Si Pidi vino de la Microsoft Store, todo eso queda dentro de su paquete, en `%LOCALAPPDATA%\Packages`, y no en los lugares de arriba.

Pidi no guarda una lista de los documentos que abrís, aunque Windows puede tener la suya en «Recientes». Las contraseñas solo están en la memoria mientras el documento está abierto. Al desinstalar Pidi se borra todo lo que guardó de esta lista.

## Preguntas

Abrí un aviso en [github.com/reiterstahl/pidi](https://github.com/reiterstahl/pidi/issues). No adjuntes documentos privados.

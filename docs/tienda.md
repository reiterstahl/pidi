# Pidi en la Microsoft Store

Publicado el 31 de diciembre de 2026: [apps.microsoft.com/detail/9N5LNBW64Z6X](https://apps.microsoft.com/detail/9N5LNBW64Z6X).

El paquete lleva los mismos programas que el instalador. Pidi se da cuenta de que vino de la Store y cambia solo esto:

| | Con el instalador | Con la Store |
|---|---|---|
| Versiones nuevas | El menú abre la página de Pidi | El menú abre las actualizaciones de la Store, que también las instala sola |
| Firmar | Una casilla al instalar | «Firma digital de Costa Rica», en el menú. Viene encendida si la región de Windows es Costa Rica |
| Preferencias y datos | `HKCU\Software\Pidi` y `%LOCALAPPDATA%\Pidi` | Adentro del paquete. Windows los borra al desinstalar |
| Lector predeterminado | Se elige en la Configuración | Igual, en la página que Windows le da al paquete |

## Decisiones

- **Un solo permiso especial, `runFullTrust`.** Lo necesita cualquier programa de Windows clásico. No se pide `unvirtualizedResources`: Pidi abriría entre 10 y 30 ms antes, pero la identificación y la firma manuscrita de la persona quedarían en el equipo después de desinstalarlo, y Microsoft tiene que aprobarlo aparte.
- **Las copias para el Agente GAUDI van en `LocalState`,** la carpeta del paquete que los demás programas sí ven. Lo que se escribe en el resto de AppData, Windows lo desvía a un lugar que GAUDI no mira.
- **El paquete se sube sin firmar.** Lo firma Microsoft al aprobarlo. Esa firma no sirve para el instalador de la web.

## Armarlo

El trabajo [Tienda](../.github/workflows/tienda.yml), lanzado a mano desde GitHub o con una rama `prueba-tienda/…`:

1. Compila los programas igual que para una versión.
2. Arma el paquete y le pasa la revisión previa de Microsoft (Windows App Certification Kit).
3. Lo instala en un Windows descartable y lo usa como una persona: abre, activa la firma, firma con una tarjeta de mentira y con un GAUDI de mentira, y lo desinstala.
4. Mide cuánto tarda en abrir, contra el mismo Pidi sin paquete.

El 30 de diciembre de 2026, en dos equipos de GitHub y con 25 aperturas por caso, el paquete tardó entre 25 y 52 ms más con la factura, y entre 36 y 64 ms más con el escaneo.

El paquete queda en el artefacto `paquete-para-la-tienda`. Las capturas de la ficha, en `capturas`: son las que empiezan con `es-1` a `es-4` y `en-1` a `en-4`.

## Subirlo la primera vez

1. En Partner Center, reservar el nombre **Pidi**.
2. En **Product identity**, copiar los tres datos a [identidad.json](../tienda/identidad.json): `Package/Identity/Name` en `nombre`, `Package/Identity/Publisher` en `editor` y `Package/Properties/PublisherDisplayName` en `autor`. No son secretos: van adentro de cualquier paquete.
3. Correr el trabajo **Tienda** y bajar `paquete-para-la-tienda`.
4. Llenar la ficha de una vez: en Partner Center, **Export listing**. Con ese CSV y las capturas, `python3 tools/ficha-tienda.py exportado.csv capturas pidi-ficha` arma una carpeta con los textos en [español](../tienda/ficha/es.md) y en [inglés](../tienda/ficha/en.md). Se carga con **Import listings › Import folder**.
5. Completar el resto del envío con lo de abajo.

| Dónde | Qué poner |
|---|---|
| Precio | Gratis, en todos los mercados |
| Categoría | Productivity |
| Política de privacidad | `https://github.com/reiterstahl/pidi/blob/main/docs/privacy.md` |
| Sitio web | `https://pidi.centeran.com` |
| Contacto de soporte | `https://github.com/reiterstahl/pidi/issues` |
| ¿Accede a información personal? | Sí. Con la firma activada, guarda en el equipo el nombre y la identificación de quien firma |
| Clasificación por edades | Es una utilidad: sin violencia, compras, chat ni contenido de otras personas |

### Por qué usa `runFullTrust`

> Pidi is a native Win32 desktop application written in Rust. runFullTrust is required to run its Win32 process, load its bundled PDF library (pdfium.dll), open the PDF files the user double-clicks from any folder, and print through the standard Windows print dialog. It runs with the user's normal permissions, never asks for elevation, and installs no services or drivers.

### Notas para quien lo certifica

> Open any PDF to test the app. No account is needed.
>
> Digital signing is optional and off by default outside Costa Rica. It can be turned on with right-click › "Costa Rica digital signature". It requires a national digital signature issued by Costa Rica's Central Bank, on a smart card or on a phone, so it can't be fully tested without one. Without it, Pidi explains what is missing and the document stays untouched.
>
> Pidi connects to the internet only to check certificates of signed documents and to sign, as described in the privacy policy. Source code: https://github.com/reiterstahl/pidi

## Cada versión nueva

La sube GitHub, con el trabajo [Subir a la tienda](../.github/workflows/subir-tienda.yml). No usa ninguna clave: Microsoft confía en el entorno `tienda` de este repositorio, que solo puede usar `main`. Es el mismo de Zas.

1. Subir el número en `Cargo.toml`. La Store no acepta dos veces el mismo.
2. Escribir las novedades en la última sección de [es.md](../tienda/ficha/es.md) y [en.md](../tienda/ficha/en.md): lo que cambió desde la versión que está **en la Store**, hasta 1.500 caracteres. Revisar también la descripción y las características, porque reemplazan a las que haya.
3. Integrar en `main`, correr **Tienda** ahí y anotar el número de la corrida:

   ```sh
   gh workflow run tienda.yml --ref main
   gh run list -w tienda.yml -L 3
   ```

4. Armar el borrador, y revisar el paquete y las novedades en el registro:

   ```sh
   gh workflow run subir-tienda.yml --ref main -f modo=borrador -f corrida=NUMERO
   ```

5. Con el visto bueno de Rolo para esa versión, mandarlo a certificar. Si lo aprueban, se publica:

   ```sh
   gh workflow run subir-tienda.yml --ref main -f modo=enviar -f corrida=NUMERO
   ```

`modo=comprobar`, sin corrida, muestra cómo va y qué versión está en la Store.

- **Cambia** el paquete, la descripción, las características y las novedades. Las capturas, la descripción corta, los términos de búsqueda y lo demás quedan como estaban: eso se cambia en Partner Center.
- **Un borrador que armó este trabajo no se edita en Partner Center:** después ya no se puede mandar desde acá. Si pasó, se borra ahí y se arma de nuevo.

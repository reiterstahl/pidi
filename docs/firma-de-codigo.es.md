# Política de firma de código

[English](code-signing.md)

**Las versiones todavía no están firmadas.** La 1.6.0 y las anteriores no tienen firma digital. En diciembre de 2026, Pidi se postuló a [SignPath Foundation](https://signpath.org/), que firma proyectos de código abierto. Todavía no lo aceptó, y podemos volver a postularlo más adelante. Esta página explica cómo se van a firmar las versiones si lo acepta. La firma de código será gratuita, por medio de [SignPath.io](https://signpath.io/), con un certificado de SignPath Foundation.

## Quién hace qué

| Papel | Quién |
|---|---|
| Hace y revisa los cambios | [@reiterstahl](https://github.com/reiterstahl) |
| Aprueba cada firma | [@reiterstahl](https://github.com/reiterstahl) |

Lo que propone cualquier otra persona se revisa antes de integrarlo. Las cuentas con alguno de esos papeles usan verificación en dos pasos en GitHub y en SignPath.

## Qué se firma

`pidi.exe`, `medidor.exe`, `pidi-firma.exe`, el instalador y el desinstalador: solo programas compilados con el código de este repositorio.

`pdfium.dll` no la firmamos nosotros. Viene de [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries), en una versión fija, y la compilación se detiene si su SHA-256 no coincide.

## Cómo se hace una versión

1. Una etiqueta de versión en `main` inicia el flujo [Publicar](../.github/workflows/publicar.yml), en equipos de GitHub.
2. Corre las pruebas y compila los programas con [tools/compilar.sh](../tools/compilar.sh).
3. SignPath comprueba de dónde salieron, una persona aprueba el pedido y SignPath los firma. La clave nunca sale de SignPath.
4. El instalador se arma con los programas firmados, y se aprueba y se firma igual.
5. El resultado queda en un borrador. Lo publica una persona.

Lo que SignPath tiene que revisar en cada archivo está en [.signpath](../.signpath).

## Privacidad

Pidi solo se conecta para comprobar una firma digital, o para firmar cuando se lo pedís. Ver la [política de privacidad](privacidad.es.md).

## Avisar de un problema

Si un archivo firmado te parece sospechoso, [abrí un aviso](https://github.com/reiterstahl/pidi/issues) o escribile a SignPath, a support@signpath.io.

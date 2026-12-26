[English](measuring.md) · **Español**

# Cómo se mide

`medidor.exe` abre cada lector con un documento de muestra y mira la pantalla con Desktop Duplication. El reloj arranca al lanzar el lector y para en el primer cuadro en el que la página **se puede leer**. No usa nada de lo que informe el propio lector.

## Qué cuenta como legible

La primera página de cada documento que se mide lleva el mismo patrón. Tienen que verse las tres partes:

- un bloque magenta, para ubicar la página y saber su zoom;
- quince barras de 2 puntos de ancho que se distingan entre sí;
- trazos donde va la línea del total.

Una ventana vacía, un indicador de carga o una vista previa borrosa no detienen el reloj. El momento en que se vio el bloque por primera vez se guarda aparte.

## Método

- La precisión es de un cuadro de pantalla: 16,7 ms a 60 Hz.
- Cada apertura es un proceso nuevo, con el archivo ya en la caché de Windows.
- El orden de los lectores rota en cada corrida.
- La primera corrida va aparte, porque puede incluir cargar el programa del disco.
- Los lectores que ya estén abiertos se omiten. Edge se mide con un perfil temporal propio.
- Desde 20 corridas, la tabla agrega el percentil 95 (P95).
- Se guardan todas las aperturas, también los fallos y su motivo. Tras dos fallos seguidos, ese lector se deja de medir.

`--detalle` informa además cuándo la página deja de cambiar y la memoria privada máxima del lector con sus procesos hijos.

## Uso

Pon `medidor.exe` junto a `pidi.exe`, cierra tus lectores de PDF, ejecútalo y no uses el equipo.

| Opción | Qué hace |
|---|---|
| `--corridas 8` | Corridas por lector y documento |
| `--completo` | Los cinco documentos, 21 corridas |
| `--detalle` | Mide también la página definitiva y la memoria |
| `--documento archivo.pdf` | Mide otro documento. Debe llevar el patrón; se puede repetir |
| `--solo Nombre` | Solo los lectores cuyo nombre contenga ese texto |
| `--lector "Nombre=C:\ruta\lector.exe\|opciones"` | Agrega un lector; se puede repetir |

Los resultados quedan en `resultados/`: `resumen.md`, `medidas.csv` y las marcas propias de Pidi, `marcas-*.jsonl`.

## Límites

- Cada lector abre con su tamaño de ventana. Se informa el zoom para saber cuándo difieren.
- Todavía no se mide con la caché de archivos fría ni con el lector ya abierto.
- El detector se probó con páginas dibujadas y en Wine; falta contrastarlo con una grabación en un Windows real.

# Pruebas en Asu

Asu es una máquina virtual de Rolando con Linux y Docker. Compila y prueba Pidi sin gastar minutos de GitHub Actions. Su ejecutor para este repositorio se llama `casa-6` y lleva la etiqueta `casa`.

## Qué corre y dónde

| Flujo | Dónde | Qué hace | Cuándo |
|---|---|---|---|
| `pruebas.yml` | Asu | `tools/compilar.sh --pruebas`, `tools/probar-exe.sh` y `tools/probar-wine.sh` | En cada PR, al subir a `main` y a mano |
| `windows.yml` | GitHub, `windows-latest` | Pruebas del núcleo y de las firmas en un Windows real | A mano o con una rama `prueba-windows/…` |

Asu es Linux: **no reemplaza a Windows**. Lo que toque `firmas.rs` sigue necesitando `windows.yml`, y los tiempos de arranque solo valen en el Windows de Rolando (`tools/en-windows.sh`). Los cambios que son solo de documentación no lanzan pruebas.

## Lanzarlo a mano

```bash
gh workflow run pruebas.yml --ref mi-rama
gh run watch
```

Tarda unos 3 minutos; la primera vez, cerca del doble, mientras arma las imágenes de Docker. Si algo falla, las capturas de Wine quedan adjuntas a la corrida por 5 días.

Si Asu está apagada, el trabajo espera en cola hasta un día. Para no esperar, se manda a GitHub, que sí gasta minutos:

```bash
gh workflow run pruebas.yml --ref mi-rama -f equipo=github
```

La variable `CI_RUNNER=github` del repositorio manda ahí todas las corridas.

## Escribir otro flujo para Asu

```yaml
jobs:
  ejemplo:
    if: github.event.repository.private
    runs-on: [self-hosted, casa]
    timeout-minutes: 30
```

- Tiene Docker, Python 3, Git, curl y OpenSSL. **No tiene Rust, MinGW, Wine ni NSIS**: se usan con las imágenes de `tools/Dockerfile`, igual que en desarrollo.
- Cada trabajo empieza sin contenedores ni volúmenes de Docker. Las imágenes quedan guardadas entre corridas.
- Corre un trabajo a la vez. La máquina se comparte con otros proyectos: conservar los límites de memoria y CPU de `tools/`.

## Reglas

- **Antes de hacer público este repositorio, quitar el ejecutor** en Settings › Actions › Runners. En uno público, cualquiera podría abrir un PR que ejecute código en la casa de Rolando. La condición `private` del flujo no alcanza, porque un PR también puede cambiar el flujo.
- Ni claves de firma ni contraseñas en trabajos que corran en Asu. Firmar o publicar una versión va en GitHub.

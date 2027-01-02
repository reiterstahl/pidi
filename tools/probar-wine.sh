#!/usr/bin/env bash
# Prueba con Wine: usa Pidi como una persona y guarda capturas en .cache/humo.
# Los tiempos de Wine no dicen nada sobre Windows. Uso: [ESCENAS="leer zoom"] tools/probar-wine.sh
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. tools/turnos.sh
docker build -q --target probar -t pidi-probar tools >/dev/null || exit 1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
dist=$PWD/dist/Pidi-$version; [[ -d $dist ]] || { echo "Falta compilar"; exit 1; }
salida=$PWD/.cache/humo; mkdir -p "$salida"
openssl x509 -inform der -in muestras/firmas/raiz.cer -out .cache/raiz.pem || exit 1
read -ra escenas <<<"${ESCENAS:-leer bienvenida zoom errores tamanos teclado firmas enlinea certificado presentaciones suave manita buscar seleccionar contrasena idiomas version enlaces marcadores indice_largo imprimir guardar barra mediciones medidor instalador}"
for e in "${escenas[@]}"; do
  # La del instalador es la más pesada: va sola, o Wine no llega a tiempo a abrir y dibujar.
  [[ $e == instalador ]] && wait
  rm -rf "${salida:?}/${e:?}"*
  turno "$(nucleos 4)" 1500
  timeout -k 5 90 docker run --rm --init --network none --memory=1500m "${CUIDADO[@]}" "${PARA_WINE[@]}" --cpus="$(nucleos 2)" --user "$(id -u):$(id -g)" \
    -e HOME=/tmp/casa -e LC_ALL=C.UTF-8 -e ESCENA="$e" -e VERSION="$version" -e WINEDEBUG=-all,warn+seh -v "$dist:/dist:ro" -v "$PWD/dist/firma:/firma:ro" -v "$PWD/dist/Instalar-Pidi-$version.exe:/instalar.exe:ro" -v "$salida:/salida" \
    -v "$PWD/tools:/tools:ro" -v "$PWD/muestras/firmas:/firmas:ro" \
    -v "$PWD/.cache/raiz.pem:/etc/ssl/certs/ca-certificates.crt:ro" pidi-probar bash -c '
      mkdir -p $HOME; cp -r /dist /tmp/pidi; cp /instalar.exe /tmp; cd /tmp/pidi
      (Xvfb :9 -screen 0 1920x1080x24 >/dev/null 2>&1 &); export DISPLAY=:9; sleep 1
      wineboot -i >/dev/null 2>&1; . /tools/escenas.sh; '"$e"'
      grep -q "EXCEPTION_ACCESS_VIOLATION" /tmp/pidi.log 2>/dev/null && { echo "FALLA: Pidi leyó memoria que no es suya"; cp /tmp/pidi.log "/salida/$ESCENA-memoria.log"; }; echo LISTO' >"$salida/$e.txt" 2>&1 &
done
wait
fallo=0
for e in "${escenas[@]}"; do
  if grep -q '^LISTO$' "$salida/$e.txt" && ! grep -q '^FALLA' "$salida/$e.txt"; then echo "✔ $e"
  else echo "✘ $e"; tail -n 8 "$salida/$e.txt"; fallo=1; fi
done
exit $fallo

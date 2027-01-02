#!/usr/bin/env bash
# Firma con Wine de punta a punta: Pidi, el complemento y una tarjeta de mentira. Guarda capturas en .cache/humo-firma.
# Uso: [ESCENAS="firmar"] tools/probar-firma-wine.sh, después de compilar.sh y compilar-firma.sh --pruebas.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
. tools/turnos.sh
docker build -q --target probar -t pidi-probar tools >/dev/null && docker build -q --target firmas -t pidi-firmas tools >/dev/null || exit 1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); exes=$PWD/.cache/firma-pruebas
salida=$PWD/.cache/humo-firma; mkdir -p "$salida"
read -ra escenas <<<"${ESCENAS:-firmar firmar_indice firmar_giradas firmar_problemas firmar_clave firmar_ingles firmar_telefono telefono_problemas firmar_franja firmar_mia mia_ingles}"
quien="$(id -u):$(id -g)"
una() {
  local e=$1 mesa=$PWD/.cache/autoridad-$1 aut
  rm -rf "$mesa" "${salida:?}/$e"; mkdir -p "$mesa" "$salida/$e/firmados"
  # Sin red: los dos comparten la de adentro, y las consultas de la firma no salen de ahí.
  aut=$(docker run -d --rm --init --network none --memory=300m --user "$quien" -v "$PWD/tools:/tools:ro" -v "$mesa:/autoridad" \
    pidi-firmas /venv/bin/python /tools/autoridad.py /autoridad) || return
  for _ in $(seq 100); do [[ -e $mesa/lista ]] && break; sleep 0.1; done
  timeout -k 5 100 docker run --rm --init --network "container:$aut" --memory=1500m "${CUIDADO[@]}" "${PARA_WINE[@]}" --cpus="$(nucleos 2)" --user "$quien" \
    -e HOME=/tmp/casa -e LC_ALL=C.UTF-8 -e ESCENA="$e" -e VERSION="$version" -e WINEDEBUG=-all,warn+seh \
    -e PIDI_PRUEBA_MODULO='Z:\exes\tarjeta_falsa.dll' -e PIDI_PRUEBA_TSA=http://127.0.0.1:47612/tsa \
    -e PIDI_PRUEBA_RAIZ='Z:\autoridad\raiz.cer' -e PIDI_PRUEBA_TARJETA='Z:\autoridad\tarjeta' -e PIDI_PRUEBA_GAUDI='Z:\autoridad\gaudi' \
    -v "$PWD/dist/Pidi-$version:/dist:ro" -v "$exes:/exes:ro" -v "$salida/$e:/salida" -v "$PWD/tools:/tools:ro" -v "$mesa:/autoridad" \
    -v "$mesa/raiz.pem:/etc/ssl/certs/ca-certificates.crt:ro" pidi-probar bash -c '
      mkdir -p $HOME; cp -r /dist /tmp/pidi; mkdir /tmp/pidi/firma; cp /exes/pidi-firma.exe /tmp/pidi/firma/; cd /tmp/pidi
      (Xvfb :9 -screen 0 1920x1080x24 >/dev/null 2>&1 &); export DISPLAY=:9; sleep 1
      wineboot -i >/dev/null 2>&1; . /tools/escenas.sh; . /tools/escenas-firma.sh; '"$e"'
      grep -q "EXCEPTION_ACCESS_VIOLATION" /tmp/pidi.log 2>/dev/null && { echo "FALLA: se leyó memoria ajena"; cp /tmp/pidi.log "/salida/$ESCENA-memoria.log"; }; echo LISTO' >"$salida/$e.txt" 2>&1
  docker run --rm --network none --user "$quien" -v "$PWD/tools:/tools:ro" -v "$mesa:/autoridad:ro" -v "$salida/$e/firmados:/firmados:ro" pidi-firmas \
    bash -c 'ls /firmados/* >/dev/null 2>&1 || exit 0; /venv/bin/python -W ignore /tools/validar-firmados.py /autoridad /firmados || echo "FALLA: pyHanko no lo acepta"' >>"$salida/$e.txt" 2>&1
  docker stop -t 1 "$aut" >/dev/null
}
for e in "${escenas[@]}"; do turno "$(nucleos 4)" 1900; una "$e" & done
wait
fallo=0
for e in "${escenas[@]}"; do
  if grep -q '^LISTO$' "$salida/$e.txt" && ! grep -q '^FALLA' "$salida/$e.txt"; then echo "✔ $e"; grep '^✔' "$salida/$e.txt"
  else echo "✘ $e"; tail -n 8 "$salida/$e.txt"; fallo=1; fi
done
exit $fallo

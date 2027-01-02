#!/usr/bin/env bash
# Usa Pidi dentro de un Android, con dedos y todo: tools/probar-android.sh [serie]
#
# Hace falta un Android encendido, de verdad o virtual, a la vista de `adb`. Se compila antes con
# `tools/compilar-android.sh --emulador`: esto usa las mismas bibliotecas.
set -euo pipefail
cd "$(dirname "$0")/.."
. tools/turnos.sh
adb=(${ADB:-adb}); [[ -z ${1:-} ]] || adb+=(-s "$1")
abi=$("${adb[@]}" shell getprop ro.product.cpu.abi | tr -d '\r')
[[ -f android/build/nativo/$abi/libpidi.so ]] || { echo "falta compilar para $abi" >&2; exit 1; }
docker run --rm --init --memory=5g --memory-swap=5g "${CUIDADO[@]}" --cpus="$(nucleos 4)" --user "$(id -u):$(id -g)" \
  -v "$PWD:/src" -v "$PWD/.cache:/cache" -w /src/android pidi-android \
  ./gradlew --console=plain -q -Pabis="$abi" assembleDebug assembleDebugAndroidTest
o=android/app/build/outputs/apk
"${adb[@]}" install -r -t $o/debug/app-debug.apk >/dev/null
"${adb[@]}" install -r -t $o/androidTest/debug/app-debug-androidTest.apk >/dev/null
salida=$(mktemp)
"${adb[@]}" shell am instrument -w ${ESCENA:+-e escena "$ESCENA"} com.centeran.pidi.test/com.centeran.pidi.Pruebas | tee "$salida"
grep -q '^TODO BIEN' "$salida"

#!/usr/bin/env bash
# Compila Pidi para Android: tools/compilar-android.sh [--emulador]
#
# Deja `dist/Pidi-<versión>-android.apk`, para teléfonos. Con --emulador, uno aparte que también corre en el emulador.
set -euo pipefail
cd "$(dirname "$0")/.."
. tools/turnos.sh
abis=(arm64-v8a); sufijo=
[[ ${1:-} != --emulador ]] || { abis=(x86_64); sufijo=-emulador; }
declare -A RUST=([arm64-v8a]=aarch64-linux-android [x86_64]=x86_64-linux-android) MOTOR=([arm64-v8a]=android-arm64 [x86_64]=android-x64)
docker image inspect pidi-android >/dev/null 2>&1 || docker build -q -t pidi-android -f tools/Dockerfile.android tools
en_docker() {
  docker run --rm --init -e SOURCE_DATE_EPOCH --memory=5g --memory-swap=5g "${CUIDADO[@]}" --cpus="$(nucleos 4)" \
    --user "$(id -u):$(id -g)" -v "$PWD:/src" -v "$PWD/.cache:/cache" "$@"
}
mkdir -p .cache/cargo .cache/gradle .cache/android dist
rm -rf android/build/nativo
for a in "${abis[@]}"; do
  tools/pdfium.sh "${MOTOR[$a]}"
  en_docker pidi-android cargo build --locked --release -p pidi-android --target "${RUST[$a]}"
  mkdir -p "android/build/nativo/$a"
  cp "target/${RUST[$a]}/release/libpidi.so" "terceros/pdfium/${MOTOR[$a]}/lib/libpdfium.so" "android/build/nativo/$a/"
done
lista=$(IFS=,; echo "${abis[*]}")
en_docker -w /src/android pidi-android ./gradlew --console=plain -q -Pabis="$lista" ${LINT:+lintRelease} assembleRelease
version=$(sed -n 's/.*versionName = "\(.*\)"/\1/p' android/app/build.gradle.kts)
apk=dist/Pidi-$version-android$sufijo.apk
cp android/app/build/outputs/apk/release/app-release.apk "$apk"
ls -l "$apk"

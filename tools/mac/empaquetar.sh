#!/usr/bin/env bash
# Compila Pidi en una Mac y arma dist/Pidi.app, con firma local.
# Con --repartir la hace universal (Apple Silicon e Intel) y arma además dist/Pidi-VERSION-mac.dmg.
set -euo pipefail
cd "$(dirname "$0")/../.."
export MACOSX_DEPLOYMENT_TARGET=13.0
tools/pdfium.sh mac-univ
pdfium=terceros/pdfium/mac-univ
if [[ "${1:-}" == --repartir ]]; then
  rustup target add x86_64-apple-darwin aarch64-apple-darwin
  for t in x86_64-apple-darwin aarch64-apple-darwin; do cargo build --locked --release -p pidi-mac --bin pidi-mac --target $t; done
  binario=target/pidi-universal
  lipo -create -output $binario target/{x86_64,aarch64}-apple-darwin/release/pidi-mac
else
  cargo build --locked --release -p pidi-mac --bin pidi-mac
  binario=target/release/pidi-mac
fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
app=dist/Pidi.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licencias" "$app/Contents/Frameworks"
cp arte/pidi.icns "$app/Contents/Resources/"
cp $binario "$app/Contents/MacOS/Pidi"
cp $pdfium/lib/libpdfium.dylib "$app/Contents/Frameworks/"
sed "s/VERSION/$version/" tools/mac/Info.plist >"$app/Contents/Info.plist"
mkdir "$app/Contents/Resources/"{en,es}.lproj
cp tools/mac/es.strings "$app/Contents/Resources/es.lproj/InfoPlist.strings"
plutil -lint "$app/Contents/Info.plist" "$app/Contents/Resources/es.lproj/InfoPlist.strings"
licencias="$app/Contents/Resources/licencias"
cp LICENSE "$licencias/PIDI.txt"
cp $pdfium/LICENSE "$licencias/PDFIUM-BINARIOS.txt"
cp -R $pdfium/licenses "$licencias/pdfium"
python3 -c 'import sys; sys.path.insert(0, "tools")
from licencias import reunir
print(reunir(".", ["pidi-mac"], "aarch64-apple-darwin"))' >"$licencias/RUST.txt"
# Con el modo reforzado, macOS no deja que otros programas inyecten bibliotecas ni cambien su código.
codesign --force --options runtime --sign - "$app/Contents/Frameworks/libpdfium.dylib"
codesign --force --options runtime --entitlements tools/mac/permisos.plist --sign - "$app"
[[ "${1:-}" == --repartir ]] || exit 0

# Las dos mitades, tanto del programa como de PDFium, tienen que servir desde el macOS que se promete.
minimo=$(plutil -extract LSMinimumSystemVersion raw "$app/Contents/Info.plist")
for que in "$app/Contents/MacOS/Pidi" "$app/Contents/Frameworks/libpdfium.dylib"; do
  lipo "$que" -verify_arch x86_64 arm64
  for arq in x86_64 arm64; do
    pide=$(vtool -arch "$arq" -show-build "$que" | awk '$1 == "minos" || $1 == "version" {print $2; exit}')
    if [[ -z "$pide" || "$(printf '%s\n' "$pide" "$minimo" | sort -V | tail -n 1)" != "$minimo" && "$pide" != "$minimo.0" ]]; then
      echo "$que para $arq pide macOS ${pide:-desconocido} y el plist declara $minimo" >&2
      exit 1
    fi
  done
done
disco=$(mktemp -d)
# La imagen se termina en el mismo volumen antes de reemplazar la anterior.
temporal=$(mktemp -d dist/.pidi.XXXXXXXX)
trap 'rm -rf "$disco" "$temporal"' EXIT
cp -R "$app" "$disco/"
ln -s /Applications "$disco/Applications"
cp tools/mac/LEEME.txt "$disco/Leeme - Read me.txt"
dmg=dist/Pidi-$version-mac.dmg
# A veces macOS todavía está revisando la carpeta y dice «Resource busy».
for i in 1 2 3; do
  rm -f "$temporal/Pidi.dmg"
  hdiutil create -quiet -volname "Pidi $version" -srcfolder "$disco" -fs HFS+ -format ULFO "$temporal/Pidi.dmg" && break
  [[ $i == 3 ]] && exit 1
  sleep 5
done
mv -f "$temporal/Pidi.dmg" "$dmg"
ls -l "$dmg"

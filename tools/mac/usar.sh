#!/usr/bin/env bash
# Instala Pidi desde el dmg de dist/, que es lo que baja la gente, y lo usa con teclado y ratón.
# Va con el arnés ya compilado: tools/mac/usar.sh ./probar-mac. Las capturas quedan en usar/.
set -euo pipefail
cd "$(dirname "$0")/../.."
shasum -a 256 dist/*.dmg
montado=$(mktemp -d)
hdiutil attach -nobrowse -mountpoint "$montado" dist/Pidi-*-mac.dmg
ls -la "$montado"
rm -rf instalada && mkdir instalada
cp -R "$montado/Pidi.app" instalada/
hdiutil detach "$montado"
codesign --verify --deep --strict --verbose=2 instalada/Pidi.app
firma=$(codesign -dv instalada/Pidi.app 2>&1)
grep -E 'flags=.*runtime' <<<"$firma"
"$1" instalada/Pidi.app muestras usar

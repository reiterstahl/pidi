# Entorno para compilar Pidi hacia Windows desde Linux y probarlo con Wine.
FROM rust:1-trixie AS compilar
RUN apt-get update && apt-get install -y --no-install-recommends \
      gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 cmake nasm \
    && rm -rf /var/lib/apt/lists/*
RUN rustup target add x86_64-pc-windows-gnu aarch64-apple-darwin && rustup component add clippy rustfmt
ENV CARGO_HOME=/cache/cargo CARGO_TARGET_DIR=/src/target
RUN mkdir -p /cache/cargo && chmod 777 /cache /cache/cargo
RUN apt-get update && apt-get install -y --no-install-recommends nsis python3 \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src

FROM debian:trixie-slim AS probar
RUN apt-get update && apt-get install -y --no-install-recommends \
      wine wine64 xvfb xauth libgl1-mesa-dri libglx-mesa0 libegl1 imagemagick xdotool xclip fonts-dejavu-core libxcomposite1 \
    && rm -rf /var/lib/apt/lists/*
# Wine no trae Segoe UI y DirectWrite no la reemplaza: DejaVu ocupa su nombre en las pruebas.
RUN apt-get update && apt-get install -y --no-install-recommends python3-fonttools \
    && rm -rf /var/lib/apt/lists/* && python3 -c "from fontTools.ttLib import TTFont; \
f = TTFont('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf'); \
[f['name'].setName('SegoeUI' if n.nameID == 6 else 'Segoe UI', n.nameID, n.platformID, n.platEncID, n.langID) \
 for n in list(f['name'].names) if n.nameID in (1, 4, 6, 16)]; \
f.save('/usr/share/fonts/truetype/segoe-de-prueba.ttf')"
# El instalador de NSIS es de 32 bits.
RUN dpkg --add-architecture i386 && apt-get update \
    && apt-get install -y --no-install-recommends wine32:i386 && rm -rf /var/lib/apt/lists/*

# Los PDF de prueba. Con versiones distintas de reportlab o Pillow cambian los bytes, no el contenido.
FROM debian:trixie-slim AS muestras
RUN apt-get update && apt-get install -y --no-install-recommends \
      python3-reportlab python3-pil python3-pypdf fonts-dejavu-core qpdf \
    && rm -rf /var/lib/apt/lists/*

# Los PDF firmados de muestras/firmas, con certificados inventados.
FROM muestras AS firmas
RUN apt-get update && apt-get install -y --no-install-recommends python3-venv \
    && rm -rf /var/lib/apt/lists/* \
    && python3 -m venv /venv && /venv/bin/pip install --no-cache-dir -q pyHanko==0.38.2 reportlab==4.4.4

# Escenas de probar-wine.sh; corren dentro del contenedor, en /tmp/pidi.

foto() { sleep "${2:-0.5}"; import -window root "/salida/$1.png"; }
tecla() { xdotool key --clearmodifiers "$@"; sleep 0.15; }
titulo() { xdotool search --name 'Pidi$' getwindowname 2>/dev/null | head -1; }
# Una falla corta la escena: lo que sigue ya no diría nada.
# La segunda captura dice si algo venía tarde o no iba a venir nunca.
falla() {
  echo "FALLA: $1 (carga del equipo: $(cut -d' ' -f1-3 /proc/loadavg))"; import -window root "/salida/$ESCENA-falla.png"
  sleep 6; import -window root "/salida/$ESCENA-falla-despues.png"
  cmp -s "/salida/$ESCENA-falla.png" "/salida/$ESCENA-falla-despues.png" && echo "Seis segundos después, igual"
  exit 1
}
espera_titulo() {
  for _ in $(seq 100); do [ "$(titulo)" = "$1" ] && return; sleep 0.1; done
  falla "se esperaba el título «$1» y hay «$(titulo)»"
}
# Cuántos píxeles magenta (del patrón) hay en pantalla.
magenta() {
  import -window root -depth 8 rgb:- | python3 -c '
import sys; d = sys.stdin.buffer.read()
print(sum(1 for i in range(0, len(d), 12) if d[i] > 250 and d[i + 1] < 5 and d[i + 2] > 250) * 4)'
}
# En un Wine recién creado y con el equipo cargado, la primera página puede tardar varios segundos: se espera a que
# esté dibujada, y no un tiempo fijo. Cuánto tarda en Windows se mide aparte.
espera_pagina() {
  for _ in $(seq 60); do
    import -window root -crop 660x930+630+108 -depth 8 rgb:- | python3 -c '
import sys; d = sys.stdin.buffer.read()
sys.exit(len({d[i:i + 3] for i in range(0, len(d), 3)}) < 20)' && return; sleep 0.1
  done
  falla 'la página no aparece'
}
espera_magenta() {
  local m
  for _ in $(seq 40); do m=$(magenta); [ "$m" -ge "$2" ] && [ "$m" -le "$3" ] && return; sleep 0.1; done
  falla "$1: se esperaban entre $2 y $3 píxeles magenta y hay $m"
}
abre() { (wine pidi.exe "$@" >>/tmp/pidi.log 2>&1 &); }
raton() { xdotool mousemove "$1" "$2"; sleep 0.1; }
cierra() {
  tecla ctrl+w; for _ in $(seq 30); do [ -z "$(titulo)" ] && return; sleep 0.1; done
  falla 'Ctrl+W no cierra'
}

leer() {
  mkdir -p '/tmp/carpeta con espacios/ñandú 東京'
  cp muestras/factura.pdf '/tmp/carpeta con espacios/ñandú 東京/Factura №1 año 2026.pdf'
  abre 'Z:\tmp\carpeta con espacios\ñandú 東京\Factura №1 año 2026.pdf'
  espera_titulo 'Factura №1 año 2026.pdf - Pidi'; espera_magenta 'factura' 8000 14000; foto leer-factura 1
  cierra
  abre 'muestras\largo.pdf'; espera_titulo 'largo.pdf - Pidi'; espera_magenta 'largo' 8000 14000
  tecla Right; espera_magenta 'página 2' 0 0; foto leer-pagina-2
  tecla ctrl+g; xdotool type 800; tecla Return; foto leer-pagina-800
  tecla Home; espera_magenta 'de vuelta al inicio' 8000 14000
  # Muchos cambios seguidos: tiene que quedar el último y seguir respondiendo.
  xdotool key --delay 8 --repeat 60 Right; foto leer-rafaga 1; tecla Home; espera_magenta 'tras la ráfaga' 8000 14000
  cierra
}

zoom() {
  abre 'muestras\factura.pdf'; espera_titulo 'factura.pdf - Pidi'; espera_magenta 'entera' 8000 14000; sleep 0.5
  tecla 2; espera_magenta 'al ancho' 15000 40000; foto zoom-ancho
  tecla 1; espera_magenta 'tamaño real' 12500 14000; foto zoom-real
  tecla 0; espera_magenta 'página entera' 8000 12400
  raton 860 260; for _ in 1 2 3 4 5 6; do xdotool keydown ctrl click 4 keyup ctrl; sleep 0.05; done
  espera_magenta 'con la rueda' 50000 200000; foto zoom-rueda
  raton 900 500; xdotool mousedown 1; for i in 1 2 3 4 5 6; do raton $((900 - 20 * i)) $((500 + 20 * i)); done; xdotool mouseup 1
  foto zoom-arrastrada
  xdotool key --delay 10 --repeat 14 plus; foto zoom-maximo 1; tecla 0; espera_magenta 'vuelve a entera' 8000 12400
  cierra
}

# Sin documento: el logo llega, y con un clic, Enter o soltándolo se elige qué abrir.
bienvenida() {
  local i; abre; espera_titulo 'Pidi'; for i in 1 2 3 4 5 6; do foto bienvenida-$i 0.05; done
  sleep 1; foto bienvenida; hay_color 'el punto del logo' '255 79 46' 300
  raton 960 700; xdotool click 1; sleep 1.5; foto bienvenida-dialogo; xdotool type 'Z:\tmp\pidi\muestras\factura.pdf'; tecla Return
  espera_titulo 'factura.pdf - Pidi'; espera_magenta 'desde la bienvenida' 8000 14000; foto bienvenida-abierto
  # Con el documento ya no quedan ni el logo ni su clic.
  raton 700 700; xdotool click 1; sleep 1; foto bienvenida-despues; espera_magenta 'sigue el documento' 8000 14000; cierra
  abre; espera_titulo 'Pidi'; sleep 0.8; tecla Return; sleep 1.5; foto bienvenida-enter; tecla Escape; sleep 0.5; cierra
  wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 0 /f >/dev/null 2>&1
  abre; espera_titulo 'Pidi'; foto bienvenida-oscura 1.2; hay_color 'el punto sobre oscuro' '255 79 46' 300; cierra
}

errores() {
  abre; espera_titulo 'Pidi'; foto errores-bienvenida 1.5; cierra
  abre 'muestras\danado.pdf'; espera_titulo 'danado.pdf - Pidi'; foto errores-danado 1.5
  # Desde el error, el diálogo de Windows abre otro.
  tecla ctrl+o; sleep 1.5; foto errores-dialogo; xdotool type 'Z:\tmp\pidi\muestras\factura.pdf'; tecla Return
  espera_titulo 'factura.pdf - Pidi'; espera_magenta 'se recupera' 8000 14000; foto errores-recuperado; cierra
  abre 'muestras\protegido.pdf'; espera_titulo 'protegido.pdf - Pidi'; foto errores-protegido 1.5; cierra
  abre 'muestras\no-existe.pdf'; espera_titulo 'no-existe.pdf - Pidi'; foto errores-no-existe 1.5; cierra
  mv pdfium.dll otra.dll; abre 'muestras\factura.pdf'; espera_titulo 'factura.pdf - Pidi'; foto errores-sin-pdfium 1.5; cierra
}

tamanos() {
  abre 'muestras\tamanos.pdf'; espera_titulo 'tamanos.pdf - Pidi'; foto tamanos-1 1.5
  for i in 2 3 4 5 6 7; do tecla Right; foto tamanos-$i 0.4; done
  cierra
  abre 'muestras\formulario.pdf'; espera_titulo 'formulario.pdf - Pidi'; foto tamanos-formulario 1.5; cierra
}

teclado() {
  wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 0 /f >/dev/null 2>&1
  abre 'muestras\informe.pdf'; espera_titulo 'informe.pdf - Pidi'; espera_magenta 'informe' 8000 14000; sleep 0.7
  # Abrir, Guardar, Buscar, (Anterior está apagado), campo, Siguiente.
  tecla Tab; foto teclado-foco; tecla Tab; tecla Tab; tecla Tab; tecla Tab; tecla space; espera_magenta 'botón Siguiente con la barra espaciadora' 0 0
  foto teclado-oscuro
  tecla Return; tecla Tab Tab Tab Tab Tab Tab; tecla Home; espera_magenta 'inicio' 8000 14000
  tecla ctrl+g; xdotool type 99; tecla Return; foto teclado-ultima; tecla Escape
  tecla Home; tecla 2; tecla Page_Down; foto teclado-ancho-abajo
  tecla ctrl+f; xdotool type capitulo; foto teclado-buscar-oscuro 0.8; tecla Escape
  cierra
}

# Cuántos píxeles hay de un color, en tres números de 0 a 255.
color() {
  import -window root -depth 8 rgb:- | python3 -c '
import sys; d = sys.stdin.buffer.read(); c = bytes(map(int, sys.argv[1:]))
print(sum(d[i:i + 3] == c for i in range(0, len(d), 3)))' "$@"
}
franja() {
  local n
  for _ in $(seq 80); do n=$(color $2); [ "$n" -gt 15000 ] && return; sleep 0.1; done
  falla "$1: la franja no tiene el color $2 ($n)"
}

firmas() {
  local verde='225 243 232' ambar='251 240 211' rojo='251 226 226'
  while read -r nombre tono; do
    abre "Z:\\firmas\\$nombre.pdf"; espera_titulo "$nombre.pdf - Pidi"; franja "$nombre" "${!tono}"
    foto "firmas-$nombre" 0.2; [ "$nombre" = agregada ] || cierra
  done <<<'valida verde
dos-firmas verde
largo-plazo verde
alterada rojo
desconocida ambar
falta-costa-rica ambar
vencida ambar
agregada ambar'
  # Al pasar a un documento sin firma, la franja se va.
  tecla 2; foto firmas-ancho; tecla ctrl+o; sleep 1.5; xdotool type 'Z:\tmp\pidi\muestras\factura.pdf'; tecla Return
  espera_titulo 'factura.pdf - Pidi'; espera_magenta 'sin firma' 8000 14000
  [ "$(color $ambar)" -lt 100 ] || falla 'la franja quedó en un documento sin firma'
  foto firmas-ninguna; cierra
}

# Con un emisor que tarda en contestar: mientras tanto la franja es neutra, y la página ya se lee.
enlinea() {
  (python3 -c '
import http.server as h, time
class Lento(h.SimpleHTTPRequestHandler):
    def do_GET(self): time.sleep(3); super().do_GET()
    def __init__(self, *a): super().__init__(*a, directory="/firmas")
h.ThreadingHTTPServer(("127.0.0.1", 47611), Lento).serve_forever()' >/dev/null 2>&1 &); sleep 0.5
  abre 'Z:\firmas\valida.pdf'; espera_titulo 'valida.pdf - Pidi'; franja consultando '241 242 244'
  [ "$(color 255 255 255)" -gt 300000 ] || falla 'la página espera a la consulta'
  foto enlinea-consultando 0; franja vigente '225 243 232'; foto enlinea-vigente 0.2; cierra
  abre 'Z:\firmas\anulada.pdf'; espera_titulo 'anulada.pdf - Pidi'; franja anulada '251 226 226'
  foto enlinea-anulada 0.2; cierra
}

# Un clic en la franja abre la ventana de certificados de Windows; con varias firmas, pregunta cuál.
certificado() {
  ventana_cert() { xdotool search --name '^(Certificate|Certificado)$' 2>/dev/null | head -1; }
  espera_cert() { for _ in $(seq 60); do [ -n "$(ventana_cert)" ] && return; sleep 0.1; done; falla "$1: no abrió el certificado"; }
  cierra_cert() { tecla Escape; for _ in $(seq 40); do [ -z "$(ventana_cert)" ] && return; sleep 0.1; done; falla 'Escape no cierra el certificado'; }
  abre 'Z:\firmas\valida.pdf'; espera_titulo 'valida.pdf - Pidi'; franja valida '225 243 232'
  raton 960 114; foto certificado-encima; xdotool click 1; espera_cert clic; foto certificado-ventana 1; cierra_cert
  # La seña, en la página, hace lo mismo.
  raton 812 412; foto certificado-sena; xdotool click 1; espera_cert seña; cierra_cert
  # Con el teclado: de atrás para adelante, la franja es lo primero.
  tecla shift+Tab; foto certificado-foco; tecla Return; espera_cert teclado; cierra_cert
  tecla 2; foto certificado-despues; cierra
  abre 'Z:\firmas\dos-firmas.pdf'; espera_titulo 'dos-firmas.pdf - Pidi'; franja dos '225 243 232'
  raton 960 114; xdotool click 1; foto certificado-menu; tecla Down; tecla Down; tecla Return; espera_cert menu
  foto certificado-luis 1; cierra_cert; cierra
  # Si faltan los de Costa Rica, antes del certificado ofrece la página que los tiene.
  abre 'Z:\firmas\falta-costa-rica.pdf'; espera_titulo 'falta-costa-rica.pdf - Pidi'; franja falta '251 240 211'
  raton 960 114; xdotool click 1; foto certificado-faltan; tecla Down; tecla Down; tecla Return; espera_cert faltan; cierra_cert; cierra
}

# El menú se maneja con el teclado: `elige 4` baja cuatro renglones y acepta.
elige() { raton 900 500; xdotool click 3; sleep 0.5; [ -z "${2:-}" ] || foto "$2" 0; for _ in $(seq "$1"); do tecla Down; done; tecla Return; sleep 0.4; }
rueda() { xdotool click --repeat "$2" --delay 40 "$1"; sleep 0.4; }

presentaciones() {
  abre 'muestras\largo.pdf'; espera_titulo 'largo.pdf - Pidi'; espera_magenta 'una hoja' 8000 14000; sleep 0.5
  elige 8 presentaciones-menu; espera_magenta 'continuas' 8000 14000; foto presentaciones-continuas
  valor 'HKCU\Software\Pidi' Presentacion 0x1
  raton 900 500; rueda 5 6; foto presentaciones-rueda; rueda 5 6; espera_magenta 'más abajo' 0 0
  tecla ctrl+g; xdotool type 400; tecla Return; foto presentaciones-400; tecla End; foto presentaciones-fin
  tecla 2; foto presentaciones-ancho; tecla Down Down Down Up; tecla 0; tecla Home; espera_magenta 'inicio' 8000 14000
  # Una ráfaga larga no deja huecos en blanco.
  rueda 5 80; foto presentaciones-rafaga; tecla Home
  elige 10; espera_magenta 'dos continuas' 2000 14000; foto presentaciones-dos-continuas
  elige 9; foto presentaciones-dos; tecla Right; espera_magenta 'el par siguiente' 0 0; foto presentaciones-dos-siguiente
  cierra
  # La próxima vez, igual.
  abre 'muestras\informe.pdf'; espera_titulo 'informe.pdf - Pidi'; espera_magenta 'recordada' 2000 14000; foto presentaciones-recordada
  elige 7; espera_magenta 'hoja a hoja' 8000 14000; valor 'HKCU\Software\Pidi' Presentacion 0x0
  elige 13; for _ in $(seq 30); do [ -z "$(titulo)" ] && return; sleep 0.1; done; falla 'el menú no cierra Pidi'
}

suave() {
  local y1 y2
  abre 'muestras\largo.pdf'; espera_titulo 'largo.pdf - Pidi'; espera_magenta 'largo' 8000 14000; sleep 0.5; elige 8
  # A mitad de camino ya se movió, y todavía no llegó.
  xdotool key Right; sleep 0.06; import -window root /salida/suave-camino.png; sleep 1; foto suave-llegada; espera_magenta 'en la página 2' 0 0
  cmp -s /salida/suave-camino.png /salida/suave-llegada.png && falla 'no se deslizó'
  # Varias seguidas se suman, y volver lleva al mismo lugar.
  xdotool key --delay 30 Right Right Right; foto suave-5 1.2; tecla Left Left Left Left; sleep 1; espera_magenta 'de vuelta' 8000 14000
  foto suave-inicio; raton 900 500; rueda 5 3; sleep 0.6; rueda 4 3; foto suave-rueda 0.8
  cmp -s /salida/suave-inicio.png /salida/suave-rueda.png || falla 'la rueda no vuelve al mismo lugar'
  elige 11; valor 'HKCU\Software\Pidi' DesplazamientoSuave 0x0
  xdotool key Right; sleep 0.4; foto suave-directo 0; tecla Left
  elige 11; valor 'HKCU\Software\Pidi' DesplazamientoSuave 0x1; elige 12; valor 'HKCU\Software\Pidi' EfectoApertura 0x1; cierra
  # Wine no tiene miniaturas: con el efecto elegido, abre como siempre.
  abre 'muestras\factura.pdf'; espera_titulo 'factura.pdf - Pidi'; espera_magenta 'con efecto' 8000 14000; foto suave-con-efecto; cierra
}

# Cuántos píxeles hay en pantalla con el papel de ese color.
ELEGIDO='168 206 255'; HALLADO='255 226 122'; ACTUAL='255 163 92'
hay_color() { local n; for _ in $(seq 20); do n=$(color $2); [ "$n" -ge "$3" ] && [ "$n" -le "${4:-99999999}" ] && return; sleep 0.1; done; falla "$1: hay $n píxeles del color $2"; }
# Wine le pasa lo copiado al portapapeles de afuera un rato después.
copiado() { local v; for _ in $(seq 25); do v=$(xclip -o -selection clipboard 2>/dev/null | tr -d '\r'); [[ "$v" == $2 ]] && return; sleep 0.1; done; falla "$1: se copió «${v:0:200}»"; }
arrastra() { raton "$1" "$2"; xdotool mousedown 1; raton $((($1 + $3) / 2)) $((($2 + $4) / 2)); raton "$3" "$4"; xdotool mouseup 1; sleep 0.2; }

buscar() {
  abre 'muestras\largo.pdf'; espera_titulo 'largo.pdf - Pidi'; espera_magenta 'largo' 8000 14000; sleep 0.5
  tecla ctrl+f; foto buscar-panel; xdotool type --delay 40 'PAGINA 7'; hay_color 'el resultado' "$ACTUAL" 100; foto buscar-primero 0.8
  espera_magenta 'está en la página 7' 0 0
  tecla Return; foto buscar-segundo; tecla shift+Return shift+Return; foto buscar-ultimo; tecla F3; hay_color 'de vuelta' "$ACTUAL" 100
  tecla ctrl+a; xdotool type 'no esta en ningun lado'; sleep 0.6; foto buscar-nada; hay_color 'sin resultados' "$ACTUAL" 0 0
  tecla ctrl+a; xdotool type 'de 800'; hay_color 'otra vez' "$ACTUAL" 100
  # Con la página a lo ancho, el resultado queda a la vista.
  tecla Escape; hay_color 'al cerrar no queda nada' "$ACTUAL" 0 0; tecla 2; tecla ctrl+f; hay_color 'a lo ancho' "$ACTUAL" 100; foto buscar-ancho
  tecla Escape; tecla 0; tecla Home; espera_magenta 'las teclas vuelven a la página' 8000 14000
  # Continuas, con varios resultados a la vista.
  elige 8; tecla ctrl+f; tecla ctrl+a; xdotool type 'pagina'; hay_color 'continuas' "$ACTUAL" 100; tecla Escape; elige 7; cierra
  abre 'muestras\escaneo.pdf'; espera_titulo 'escaneo.pdf - Pidi'; espera_pagina; sleep 0.5; tecla ctrl+f; xdotool type recibo; foto buscar-escaneo 1; cierra
}

seleccionar() {
  local flecha texto
  abre 'muestras\largo.pdf'; espera_titulo 'largo.pdf - Pidi'; espera_magenta 'largo' 8000 14000; sleep 0.7
  tecla Right; sleep 0.5; raton 1500 900; flecha=$(cursor)
  # El título de la página 2 está arriba a la izquierda.
  local x=715 y=168; raton $x $y; texto=$(cursor); [ "$texto" != "$flecha" ] || falla 'sobre el texto no cambia el cursor'
  xdotool click --repeat 2 --delay 60 1; hay_color 'doble clic' "$ELEGIDO" 200; foto seleccionar-palabra; tecla ctrl+c; copiado 'doble clic' 'Página'
  sleep 0.6; xdotool click --repeat 3 --delay 60 1; sleep 0.2; tecla ctrl+c; copiado 'triple clic' 'Página 2 de 800'
  # También con su letra, para los programas que la entienden.
  local html; html=$(xclip -o -selection clipboard -t text/html 2>/dev/null)
  [[ $html == *"font-family:'DejaVu Sans'"*font-size:16pt*font-weight:bold*'>Página 2 de 800<'* ]] || falla "el formato: «${html:0:300}»"
  sleep 0.6; arrastra 640 $y 1260 210; foto seleccionar-arrastrando; tecla ctrl+c; copiado 'arrastrando' $'Página 2 de 800\n*\n*'
  tecla Escape; hay_color 'Escape' "$ELEGIDO" 0 0
  tecla ctrl+a; hay_color 'todo' "$ELEGIDO" 20000; foto seleccionar-todo
  tecla ctrl+c; sleep 2; copiado 'todo el documento' '*Página 1 de 800*Página 800 de 800*'
  # Buscar empieza con la frase elegida.
  tecla Escape; sleep 0.6; raton $x $y; xdotool click --repeat 2 --delay 60 1; tecla ctrl+f; hay_color 'la frase elegida' "$ACTUAL" 100; foto seleccionar-y-buscar; tecla Escape Escape
  # Con la página ampliada: sobre el texto se elige, y en el margen sigue la manita.
  tecla 2; tecla Home; sleep 0.4; raton 800 900; [ "$(cursor)" = "$texto" ] || falla 'ampliada no se puede elegir'
  # Fuera de la ventana, la página baja sola.
  foto seleccionar-antes 0; raton 800 800; xdotool mousedown 1; raton 800 1075; sleep 0.8; raton 810 1076; sleep 0.4; xdotool mouseup 1; foto seleccionar-siguiendo
  cmp -s /salida/seleccionar-antes.png /salida/seleccionar-siguiendo.png && falla 'no baja al salir de la ventana'
  raton 800 600 # sin administrador de ventanas, el teclado sigue al ratón
  cierra
  abre 'muestras\sin-permisos.pdf'; espera_titulo 'sin-permisos.pdf - Pidi'; espera_pagina; sleep 0.5; hay_color 'se abre' '255 255 255' 300000
  tecla ctrl+a; hay_color 'se puede elegir' "$ELEGIDO" 1000; tecla ctrl+c; foto seleccionar-no-permite 0.8; [ -n "$(xdotool search --name '^Pidi$')" ] || falla 'no avisa que no se puede copiar'; tecla Return
  cierra
}

contrasena() {
  abre 'muestras\protegido.pdf'; espera_titulo 'protegido.pdf - Pidi'; foto contrasena-pide 1
  tecla ctrl+alt+q; sleep 0.3; [ -n "$(titulo)" ] || falla 'AltGr+Q es la arroba y cerró Pidi'
  xdotool type mala; tecla Return; foto contrasena-mala 0.8; [ "$(color 255 255 255)" -lt 100000 ] || falla 'abrió con otra contraseña'
  xdotool type pidi; tecla Return; hay_color 'abre con la contraseña' '255 255 255' 300000
  foto contrasena-abierto; tecla 2; foto contrasena-ancho; cierra
  wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 0 /f >/dev/null 2>&1
  # Con el ratón, y pasando a otro documento sin escribirla.
  abre --idioma en 'muestras\protegido.pdf'; espera_titulo 'protegido.pdf - Pidi'; foto contrasena-ingles 1
  tecla ctrl+o; sleep 1.5; xdotool type 'Z:\tmp\pidi\muestras\factura.pdf'; tecla Return
  espera_titulo 'factura.pdf - Pidi'; espera_magenta 'otro documento' 8000 14000; foto contrasena-otro; cierra
}

idiomas() {
  local letra
  for i in es en; do
    # Buscar es B en español y F en inglés: cada idioma, su inicial.
    letra=b; [ $i = en ] && letra=f
    abre --idioma $i 'muestras\informe.pdf'; espera_titulo 'informe.pdf - Pidi'; espera_magenta "$i" 8000 14000; sleep 0.5
    tecla $letra; xdotool type capitulo; foto idiomas-$i 0.8; hay_color "la $letra busca" "$ACTUAL" 100; raton 900 500; xdotool click 3; foto idiomas-$i-menu 0.5; tecla Escape; cierra
    abre --idioma $i 'Z:\firmas\valida.pdf'; espera_titulo 'valida.pdf - Pidi'; franja $i '225 243 232'; foto idiomas-$i-firma 0.2; cierra
    abre --idioma $i; foto idiomas-$i-bienvenida 1.5; cierra
  done
}

# El último renglón del menú abre la página de la versión, en el idioma que corresponde, y Pidi sigue abierto.
version() {
  local i ruta esperada
  printf '#!/bin/sh\necho "$1" >>/tmp/navegador.txt\n' >/tmp/navegador; chmod +x /tmp/navegador
  wine reg add 'HKCU\Software\Wine\WineBrowser' /v Browsers /d /tmp/navegador /f >/dev/null 2>&1
  for i in es en; do
    ruta=version; [ $i = es ] && ruta=es/version
    esperada="https://pidi.centeran.com/$ruta/#$VERSION"; rm -f /tmp/navegador.txt
    abre --idioma $i 'muestras\factura.pdf'
    espera_titulo 'factura.pdf - Pidi'; espera_magenta 'factura' 8000 14000; sleep 0.5
    raton 900 300; xdotool click 3; foto version-$i 0.5; tecla Up Return
    for _ in $(seq 60); do [ -s /tmp/navegador.txt ] && break; sleep 0.1; done
    [ "$(cat /tmp/navegador.txt 2>/dev/null)" = "$esperada" ] || falla "se esperaba $esperada y se abrió «$(cat /tmp/navegador.txt 2>/dev/null)»"
    cierra
  done
}

# Los enlaces: a dónde dicen que llevan, qué abren y qué no.
navego() { local n; for _ in $(seq 40); do n=$(cat /tmp/navegador.txt); [ "$n" = "$2" ] && { : >/tmp/navegador.txt; return; }; sleep 0.1; done; falla "$1: se esperaba «$2» y se abrió «$n»"; }
enlaces() {
  local y de; printf '#!/bin/sh\necho "$1" >>/tmp/navegador.txt\n' >/tmp/navegador; chmod +x /tmp/navegador; : >/tmp/navegador.txt
  for de in Browsers Mailers; do wine reg add 'HKCU\Software\Wine\WineBrowser' /v $de /d /tmp/navegador /f >/dev/null 2>&1; done
  abre --idioma es 'muestras\enlaces.pdf'; espera_titulo 'enlaces.pdf - Pidi'; espera_pagina; sleep 0.5
  de=$(raton 900 700; cursor); raton 720 212; foto enlaces-encima; [ "$(cursor)" != "$de" ] || falla 'el cursor no cambia'
  xdotool click 1; navego web 'https://ejemplo.com/a?b=1&c=%22d%20e%22'
  raton 720 246; xdotool click 1; navego correo mailto:hola@ejemplo.com
  raton 720 279; xdotool click 1; navego 'sin principio' http://www.ejemplo.com/corta
  raton 820 346; foto enlaces-escrito; xdotool click 1; navego escrito https://ejemplo.com/escrito
  # Ni archivos, ni JavaScript, ni con otro protocolo. Y elegir el texto de un enlace no lo abre.
  for y in 391 424 458 491; do raton 720 $y; xdotool click 1; done; foto enlaces-no 1
  arrastra 686 212 792 212; foto enlaces-elegido 0.3; tecla ctrl+c; copiado elegido 'Una página web'
  [ -s /tmp/navegador.txt ] && falla "se abrió «$(cat /tmp/navegador.txt)»"
  # A otra página, a la altura que dice.
  raton 720 313; foto enlaces-adentro; xdotool click 1; foto enlaces-pagina-3 1; tecla Home; sleep 0.5
  tecla 2; sleep 0.5; foto enlaces-ancho; cierra
}

# El índice: aparece solo si el documento lo trae, y lleva a cada parte con el ratón y con el teclado.
marcadores() {
  abre --idioma es 'muestras\marcadores.pdf'; espera_titulo 'marcadores.pdf - Pidi'; espera_magenta 'la primera página' 8000 14000; sleep 0.7
  foto marcadores-solo 0; tecla m; foto marcadores-cerrado 0.8; valor 'HKCU\Software\Pidi' Marcadores 0x0
  cmp -s /salida/marcadores-solo.png /salida/marcadores-cerrado.png && falla 'no aparecieron solos'
  tecla m; foto marcadores-abierto 0.8; valor 'HKCU\Software\Pidi' Marcadores 0x1; espera_magenta 'sigue en la primera' 8000 14000
  # Baja hasta «4. Productores», y Enter lleva sin soltar el teclado.
  tecla Down Down Down Down Down Down; tecla Return; espera_magenta 'productores' 0 0; foto marcadores-productores
  tecla Left; foto marcadores-plegado; tecla Right Right Down Return; foto marcadores-parte
  tecla Escape; foto marcadores-escape; valor 'HKCU\Software\Pidi' Marcadores 0x0
  # Con el ratón: el botón, la flechita y un título.
  raton 830 80; xdotool click 1; foto marcadores-boton 0.8; tecla Home; espera_magenta 'el teclado sigue en la página' 8000 14000
  raton 600 200; foto marcadores-encima 0.3; xdotool click 1; foto marcadores-clic; espera_magenta 'el clic lleva' 0 0
  raton 1100 600; tecla 2; tecla Home; foto marcadores-ancho; elige 9; rueda 5 30; foto marcadores-bajando 0.8
  tecla ctrl+f; xdotool type lote; foto marcadores-buscando 0.8; tecla Escape; raton 1100 600; tecla 0; elige 8; tecla Home; sleep 0.8
  # Con el panel abierto, lo que se elige es lo que está bajo el ratón.
  raton 990 168; xdotool click --repeat 2 --delay 60 1; hay_color 'doble clic' "$ELEGIDO" 200; tecla ctrl+c; copiado 'al lado del panel' 'mejora'; tecla Escape
  # La próxima vez sigue igual, y al pasar a uno sin índice se va.
  cierra; wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 0 /f >/dev/null 2>&1
  abre --idioma en 'muestras\marcadores.pdf'; espera_titulo 'marcadores.pdf - Pidi'; foto marcadores-oscuro 1.5
  # En inglés son de la B, sola o con Ctrl, y la M no hace nada.
  tecla m; valor 'HKCU\Software\Pidi' Marcadores 0x1; tecla b; valor 'HKCU\Software\Pidi' Marcadores 0x0
  tecla ctrl+b; valor 'HKCU\Software\Pidi' Marcadores 0x1
  tecla ctrl+o; sleep 1.5; xdotool type 'Z:\tmp\pidi\muestras\factura.pdf'; tecla Return
  espera_titulo 'factura.pdf - Pidi'; espera_magenta 'sin índice' 8000 14000; foto marcadores-sin; tecla b; foto marcadores-sin-b; cierra
  cmp -s /salida/marcadores-sin.png /salida/marcadores-sin-b.png || falla 'B hace algo en un documento sin índice'
}

# Uno enorme, de tres niveles: la lista se desplaza y sigue a la lectura. Y una ventana angosta.
indice_largo() {
  python3 - >/tmp/pidi/muestras/enorme.pdf <<'P'
import sys
N, o = 200, ["<</Type/Catalog/Pages 2 0 R/Outlines 3 0 R>>"]
o.append("<</Type/Pages/Count %d/MediaBox[0 0 600 800]/Kids[%s]>>" % (N, " ".join(f"{4 + i} 0 R" for i in range(N))))
o.append(f"<</Type/Outlines/First {4 + N} 0 R/Last {4 + N + 21 * (N - 1)} 0 R>>")
o += ["<</Type/Page/Parent 2 0 R>>"] * N
for c in range(N):
    yo = 4 + N + 21 * c
    otro = lambda n, si: f"/Next {n} 0 R" if si else ""
    o.append(f"<</Title(Capitulo {c + 1})/Dest[{4 + c} 0 R/XYZ 0 800 0]/First {yo + 1} 0 R/Last {yo + 11} 0 R/Count 2{otro(yo + 21, c < N - 1)}>>")
    for p in range(2):
        a = yo + 1 + 10 * p
        o.append(f"<</Title(Parte {c + 1}.{p + 1})/Dest[{4 + c} 0 R/XYZ 0 {700 - 300 * p} 0]/First {a + 1} 0 R/Last {a + 9} 0 R/Count -9{otro(a + 10, p < 1)}>>")
        for i in range(9):
            o.append(f"<</Title(Punto {c + 1}.{p + 1}.{i + 1}, con un nombre que ocupa dos renglones)/Dest[{4 + c} 0 R/XYZ 0 {690 - 300 * p - 30 * i} 0]{otro(a + i + 2, i < 8)}>>")
d, l = b"%PDF-1.7\n", []
for i, x in enumerate(o):
    l.append(len(d)); d += f"{i + 1} 0 obj\n{x}\nendobj\n".encode()
t = len(d); d += f"xref\n0 {len(o) + 1}\n0000000000 65535 f \n".encode() + b"".join(b"%010d 00000 n \n" % i for i in l)
sys.stdout.buffer.write(d + f"trailer\n<</Size {len(o) + 1}/Root 1 0 R>>\nstartxref\n{t}\n%%EOF\n".encode())
P
  # Con los bordes de Wine, que se pueden arrastrar.
  wine reg add 'HKCU\Software\Wine\X11 Driver' /v Managed /d N /f >/dev/null 2>&1; wineserver -w
  abre --idioma es 'muestras\enorme.pdf'; espera_titulo 'enorme.pdf - Pidi'; hay_color 'la hoja' '255 255 255' 300000; sleep 0.5; tecla m m; foto indice_largo-inicio 0.8
  tecla End; tecla Return; foto indice_largo-fin; tecla Left Left; foto indice_largo-afuera; tecla Right Right Right; tecla Down Down Down; foto indice_largo-tres-niveles
  # Sin tocar el panel, sigue a la página.
  raton 1200 600; xdotool click 1; tecla ctrl+g; xdotool type 100; tecla Return; foto indice_largo-sigue 0.8
  # Con la rueda sobre la lista, la página no se mueve.
  raton 600 600; rueda 5 6; foto indice_largo-rueda; xdotool click 1; foto indice_largo-clic
  # Lo más angosta que se puede: el botón queda en su icono. Y de vuelta, más ancha.
  medidas() { eval "$(xdotool search --name 'Pidi$' getwindowgeometry --shell)"; }
  medidas; arrastra $((X + WIDTH - 3)) $((Y + HEIGHT - 3)) 900 700; foto indice_largo-angosta 1; raton 620 88; xdotool click 1; foto indice_largo-angosta-cerrado 0.8; xdotool click 1; sleep 0.5
  medidas; [ "$WIDTH" -lt 750 ] || falla "la ventana no se achicó: $WIDTH"
  arrastra $((X + WIDTH - 3)) $((Y + HEIGHT - 3)) 1700 1000; foto indice_largo-ancha 1; cierra
}

# La huella de la forma que tiene el cursor.
cursor() {
  python3 - <<'P'
import ctypes as c, hashlib
class I(c.Structure): _fields_ = [("x", c.c_short), ("y", c.c_short), ("w", c.c_ushort), ("h", c.c_ushort), ("xh", c.c_ushort), ("yh", c.c_ushort), ("s", c.c_ulong), ("p", c.POINTER(c.c_ulong)), ("a", c.c_ulong), ("n", c.c_char_p)]
x, f = c.CDLL("libX11.so.6"), c.CDLL("libXfixes.so.3")
x.XOpenDisplay.restype = c.c_void_p; f.XFixesGetCursorImage.restype = c.POINTER(I); f.XFixesGetCursorImage.argtypes = [c.c_void_p]
i = f.XFixesGetCursorImage(x.XOpenDisplay(None)).contents
print(i.w, i.h, hashlib.md5(bytes(b for n in range(i.w * i.h) for b in (i.p[n] & 0xffffffff).to_bytes(4, "little"))).hexdigest()[:8])
P
}
manita() {
  local flecha abierta cerrada
  # Un escaneo no tiene texto: en toda la hoja va la mano.
  abre 'muestras\escaneo.pdf'; espera_titulo 'escaneo.pdf - Pidi'; espera_pagina; sleep 0.5
  raton 900 500; raton 905 505; flecha=$(cursor); tecla 1; tecla plus plus plus
  # Las teclas pueden tardar en atenderse, y el puntero cambia al moverse.
  for i in $(seq 30); do raton $((900 + i % 2)) 500; abierta=$(cursor); [ "$abierta" != "$flecha" ] && break; done
  [ "$abierta" != "$flecha" ] || falla 'no sale la mano con una página más grande que la ventana'
  sleep 1; raton 900 500
  xdotool mousedown 1; sleep 0.2; cerrada=$(cursor); [ "$cerrada" != "$abierta" ] && [ "$cerrada" != "$flecha" ] || falla 'la mano no se cierra al agarrar'
  foto manita-antes 0; for i in 1 2 3 4 5; do raton $((900 - 40 * i)) $((500 - 40 * i)); done; foto manita-despues
  cmp -s /salida/manita-antes.png /salida/manita-despues.png && falla 'arrastrar no mueve la página'
  xdotool mouseup 1; sleep 0.2; [ "$(cursor)" = "$abierta" ] || falla 'al soltar no se abre la mano'
  raton 640 74; [ "$(cursor)" = "$flecha" ] || falla 'sobre la barra tiene que ser la flecha'
  echo "flecha $flecha · abierta $abierta · cerrada $cerrada"
  cierra
}

# En Wine no hay impresoras: que avise, y que Pidi siga andando.
imprimir() {
  abre 'muestras\factura.pdf'; espera_titulo 'factura.pdf - Pidi'; espera_magenta 'factura' 8000 14000; sleep 0.5
  tecla p; foto imprimir-dialogo 2; tecla Escape; sleep 0.5; tecla 2; espera_magenta 'sigue andando' 15000 40000
  tecla ctrl+p; foto imprimir-otra-vez 2; tecla Escape; sleep 0.5; cierra
}

# Una copia igual, en otra carpeta, y nunca encima de otra cosa.
elige_destino() { tecla "$1"; sleep 1.5; xdotool type --delay 20 "$2"; foto "$3"; tecla Return; sleep 1; }
guardar() {
  local otra='/tmp/otra carpeta'; mkdir -p "$otra" /tmp/adjunto; echo ajeno >"$otra/ocupado.pdf"; cp muestras/factura.pdf /tmp/adjunto/factura.pdf
  abre 'Z:\tmp\adjunto\factura.pdf'; espera_titulo 'factura.pdf - Pidi'; espera_magenta 'factura' 8000 14000; sleep 0.5
  raton 900 500; xdotool click 3; foto guardar-menu; tecla Escape
  # Sin escribir la extensión, y con las dos combinaciones.
  elige_destino ctrl+s 'Z:\tmp\otra carpeta\copia' guardar-dialogo; cmp muestras/factura.pdf "$otra/copia.pdf" || falla 'la copia no es igual'
  [ "$(titulo)" = 'factura.pdf - Pidi' ] || falla 'dejó de mostrar el original'
  # Si ya existe, lo dice y vuelve a preguntar.
  elige_destino ctrl+shift+s 'Z:\tmp\otra carpeta\ocupado.pdf' guardar-ocupado; foto guardar-ya-existe; tecla Return; sleep 1.5; foto guardar-otra-vez
  [ "$(cat "$otra/ocupado.pdf")" = ajeno ] || falla 'reemplazó un archivo'
  tecla ctrl+a; xdotool type --delay 20 'Z:\tmp\otra carpeta\segunda.pdf'; tecla Return; sleep 1
  cmp muestras/factura.pdf "$otra/segunda.pdf" || falla 'no guardó la segunda'
  # Con el original borrado, y cerrando enseguida.
  rm /tmp/adjunto/factura.pdf; elige_destino ctrl+s 'Z:\tmp\otra carpeta\a salvo.pdf' guardar-borrado; cierra
  cmp muestras/factura.pdf "$otra/a salvo.pdf" || falla 'no guardó el que se había borrado'
  # Si cambió, no se guarda.
  cp muestras/factura.pdf /tmp/adjunto/cambia.pdf; abre 'Z:\tmp\adjunto\cambia.pdf'; espera_titulo 'cambia.pdf - Pidi'; espera_magenta 'cambia' 8000 14000
  echo '% otra cosa' >>/tmp/adjunto/cambia.pdf; elige_destino ctrl+s 'Z:\tmp\otra carpeta\cambiada.pdf' guardar-cambiado; foto guardar-cambio; tecla Return
  sleep 0.5; cierra; ls -A "$otra"; [ "$(ls -A "$otra" | wc -l)" = 4 ] || falla 'quedó algo de más'
  # Sin documento no hay nada que guardar.
  abre; espera_titulo 'Pidi'; tecla ctrl+s; foto guardar-nada 1; cierra
}

# La barra: con los nombres si entran todos, solo con los iconos si no, y el cartelito al dejar el ratón encima.
barra() {
  # Fuera de la barra, pero sobre la ventana: en Wine las teclas van a lo que esté bajo el ratón.
  raton 1000 600
  abre --idioma es 'muestras\marcadores.pdf'; espera_titulo 'marcadores.pdf - Pidi'; espera_pagina; sleep 0.7; foto barra-nombres
  raton 590 74; foto barra-cartel 1.5; raton 1380 74; foto barra-cartel-ancho 1.5; raton 1000 600; sleep 0.5; foto barra-sin-cartel
  cmp -s /salida/barra-cartel.png /salida/barra-sin-cartel.png && falla 'no aparece el cartel'
  cmp -s /salida/barra-nombres.png /salida/barra-sin-cartel.png || falla 'el cartel no se fue'
  # Guardar abre su diálogo, y Ancho y Página hacen lo suyo.
  raton 590 74; xdotool click 1; sleep 1.5; foto barra-guardar; tecla Escape; sleep 0.5
  raton 1380 74; xdotool click 1; foto barra-ancho 1.5; raton 1420 74; xdotool click 1; raton 1000 600; foto barra-pagina; cierra
  wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 0 /f >/dev/null 2>&1
  wine reg add 'HKCU\Control Panel\Desktop' /v LogPixels /t REG_DWORD /d 144 /f >/dev/null 2>&1; wineserver -w
  abre --idioma en 'muestras\marcadores.pdf'; espera_titulo 'marcadores.pdf - Pidi'; sleep 1.5; foto barra-oscura; raton 560 110; foto barra-oscura-cartel 1.5; raton 1000 600; cierra
  abre --idioma es; espera_titulo 'Pidi'; foto barra-vacia 1; cierra
}

mediciones() {
  abre --tiempos 'Z:\salida\mediciones-marcas.jsonl' --salir 'muestras\factura.pdf'
  for _ in $(seq 100); do [ -s /salida/mediciones-marcas.jsonl ] && break; sleep 0.1; done
  cat /salida/mediciones-marcas.jsonl || echo 'FALLA: no escribió las marcas'
  python3 -c 'import json; m=json.load(open("/salida/mediciones-marcas.jsonl"))["marcas_ms"]; assert "cuadro_entregado_a_gdi" in m and "dibujo_fin" in m' || echo 'FALLA: faltan marcas'
  grep -qi factura /salida/mediciones-marcas.jsonl && echo 'FALLA: las marcas nombran al documento'
  sleep 1; [ -z "$(titulo)" ] || echo 'FALLA: --salir no cierra'
}

medidor() {
  # Wine no tiene Desktop Duplication: usa la copia GDI. El segundo lector no existe a propósito.
  wine medidor.exe --corridas 3 --solo Pidi --detalle --documento 'muestras\factura.pdf' --documento 'muestras\escaneo.pdf' \
    --lector 'Falso=C:\no\existe.exe' 2>&1 | tr -d '\r' | tail -45
  cp -r resultados /salida/medidor-resultados
  grep -q '^| Pidi | [0-9]' resultados/resumen.md || falla 'el resumen no tiene tiempos de Pidi'
  grep -q 'Falso;1;;;;;;no se pudo abrir' resultados/medidas.csv || falla 'no quedó anotado el fallo'
  grep -q 'dibujo_fin' resultados/resumen.md || falla 'faltan las marcas internas'
}

# Las capturas del README. No entra en la corrida normal: ESCENAS=capturas tools/probar-wine.sh
capturas() {
  ventana() { sleep 0.8; import -window root -crop 976x1002+472+52 +repage "/salida/capturas-$1.png"; }
  abre --idioma es 'muestras\informe.pdf'; espera_titulo 'informe.pdf - Pidi'; espera_pagina; sleep 0.5
  tecla Right Right; ventana claro; cierra
  wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 0 /f >/dev/null 2>&1
  abre --idioma es 'muestras\informe.pdf'; espera_titulo 'informe.pdf - Pidi'; espera_pagina; sleep 0.5
  tecla Right; tecla 2; ventana oscuro; cierra
}

# El valor de una clave del registro tiene que terminar así.
valor() {
  local v; v=$(wine reg query "$1" /v "$2" 2>/dev/null | tr -d '\r' | grep REG_ | sed 's/.*REG_[A-Z]* *//')
  [[ "$v" == *"$3" ]] || falla "$1 $2: «$v» en vez de «$3»"
}
orden() {
  wine reg query "$1" /ve 2>/dev/null | grep -qF '\Programs\Pidi\pidi.exe" "%1"' || falla "$1: no abre con Pidi"
}
no_existe() { ! wine reg query "$@" >/dev/null 2>&1 || falla "quedó en el registro: $*"; }

con_firma() {
  cmp -s "$dir/firma/pidi-firma.exe" /firma/pidi-firma.exe && [ -f "$dir/firma/LICENCIAS.txt" ] || falla "$1: falta la firma"
}

instalador() {
  local c='HKCU\Software\Classes' dir="$HOME/.wine/drive_c/users/$(whoami 2>/dev/null || echo "$USER")/AppData/Local/Programs/Pidi"
  wine reg add "$c\\.pdf\\OpenWithProgids" /v Otro.Lector /f >/dev/null 2>&1
  # Con ventanas: bienvenida, con la casilla de la firma; avance y final, sin abrir la Configuración.
  (wine /tmp/instalar.exe >/dev/null 2>&1 &)
  for _ in $(seq 100); do xdotool search --name '^(Instalación de Pidi|Pidi Setup)' >/dev/null 2>&1 && break; sleep 0.1; done
  foto instalador-1 1
  # La casilla viene sin marcar. El foco está en «Instalar»: Tab pasa a «Cancelar» y después a ella.
  tecla Tab; tecla Tab; tecla space; foto instalador-1-firma 0.5; tecla Return
  for _ in $(seq 100); do [ -e "$dir/Desinstalar.exe" ] && break; sleep 0.1; done
  foto instalador-2 3; tecla Return; sleep 1
  [ -f "$dir/pidi.exe" ] || dir=$(dirname "$(find "$HOME/.wine/drive_c/users" -name pidi.exe | head -1)")
  for f in pidi.exe pdfium.dll LICENCIAS.txt Desinstalar.exe; do [ -f "$dir/$f" ] || falla "falta $f"; done
  con_firma 'marcar la casilla'
  valor "$c\\.pdf\\OpenWithProgids" Pidi.PDF ''
  wine reg query "$c\\.pdf\\OpenWithProgids" /v Pidi.PDF >/dev/null 2>&1 || falla 'no sale en «Abrir con»'
  orden "$c\\Pidi.PDF\\shell\\open\\command"; orden "$c\\Applications\\pidi.exe\\shell\\open\\command"
  valor 'HKCU\Software\Pidi\Capabilities\FileAssociations' .pdf Pidi.PDF
  valor 'HKCU\Software\RegisteredApplications' Pidi 'Software\Pidi\Capabilities'

  # Abrir por el tipo registrado, como el Explorador cuando Pidi es el predeterminado. Wine no suma a
  # HKCR las clases del usuario y Windows sí: se copian tal cual a donde las lee.
  wine reg copy "$c\\Pidi.PDF" 'HKLM\Software\Classes\Pidi.PDF' /s /f >/dev/null 2>&1
  (wine start /progIDOpen Pidi.PDF 'Z:\tmp\pidi\muestras\factura.pdf' >/dev/null 2>&1 &)
  espera_titulo 'factura.pdf - Pidi'
  # Sin ventanas, Wine cierra su escritorio, y tarda unos 3 s en levantarlo otra vez.
  for _ in $(seq 80); do [ "$(magenta)" -gt 0 ] && break; sleep 0.1; done; espera_magenta instalado 8000 14000

  # Actualizar con Pidi abierto: lo cierra y reemplaza el programa.
  echo viejo >"$dir/LICENCIAS.txt"
  timeout 30 wine /tmp/instalar.exe /S || falla 'no se pudo actualizar'
  [ -z "$(titulo)" ] || falla 'no cerró Pidi'
  con_firma 'actualizar'
  [ "$(stat -c %s "$dir/LICENCIAS.txt")" -gt 1000 ] || falla 'no reemplazó los archivos'
  cmp -s "$dir/pidi.exe" /dist/pidi.exe || falla 'pidi.exe no es el nuevo'

  # La firma se quita y se vuelve a poner sola, con lo que recuerda.
  local copias; copias="$(dirname "$(dirname "$dir")")/Pidi/GAUDI"; mkdir -p "$copias" "$copias/../Firma"; touch "$copias/copia.pdf" "$copias/../Firma/mi-firma.png"
  wine reg add 'HKCU\Software\Pidi\Firma' /v Prueba /d 1 /f >/dev/null 2>&1
  timeout 30 wine /tmp/instalar.exe /S /SINFIRMA || falla 'no se pudo quitar la firma'
  [ ! -e "$dir/firma" ] && [ ! -e "$(dirname "$copias")" ] || falla 'quedó algo de la firma'
  no_existe 'HKCU\Software\Pidi\Firma'; [ -f "$dir/pidi.exe" ] || falla 'se fue también Pidi'
  timeout 30 wine /tmp/instalar.exe /S; [ ! -e "$dir/firma" ] || falla 'la firma se instaló sin pedirla'
  timeout 30 wine /tmp/instalar.exe /S /FIRMA; con_firma '/FIRMA'

  # Al desinstalar no queda nada de Pidi, y sigue lo ajeno.
  touch "$dir/ajeno.txt"; timeout 30 wine "$dir/Desinstalar.exe" /S
  for _ in $(seq 50); do [ -e "$dir/pidi.exe" ] || [ -e "$dir/Desinstalar.exe" ] || break; sleep 0.1; done
  [ "$(ls "$dir")" = ajeno.txt ] || falla "quedó: $(ls "$dir")"
  no_existe 'HKCU\Software\Pidi'; no_existe "$c\\Pidi.PDF"; no_existe "$c\\Applications\\pidi.exe"
  no_existe 'HKCU\Software\RegisteredApplications' /v Pidi; no_existe "$c\\.pdf\\OpenWithProgids" /v Pidi.PDF
  no_existe 'HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Pidi'
  wine reg query "$c\\.pdf\\OpenWithProgids" /v Otro.Lector >/dev/null 2>&1 || falla 'borró a otro lector'
}

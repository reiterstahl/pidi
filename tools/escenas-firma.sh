# Escenas de probar-firma-wine.sh: firmar con una tarjeta de mentira, como lo haría una persona. Van después de escenas.sh.
VERDE='225 243 232'
# El fondo del aviso, que no aparece en ninguna otra parte.
AVISO='242 247 245'

hay_pin() { xdotool search --onlyvisible --name '^(Firmar|Sign)$' 2>/dev/null | head -1; }
espera_pin() { for _ in $(seq 60); do [ -n "$(hay_pin)" ] && { sleep 0.4; return; }; sleep 0.1; done; falla "$1: no aparece la ventana del PIN"; }
sin_pin() { for _ in $(seq 100); do [ -z "$(hay_pin)" ] && return; sleep 0.1; done; falla "$1: la ventana del PIN sigue ahí"; }
# Deja un documento propio, lo abre y espera a que se vea.
documento() {
  # Sin administrador de ventanas, Wine no llega a esconder las que cree administradas.
  [ -e /tmp/docs ] || { wine reg add 'HKCU\Software\Wine\X11 Driver' /v Managed /d N /f >/dev/null 2>&1; wineserver -w; }
  mkdir -p /tmp/docs; cp "$1" "/tmp/docs/$2.pdf"; abre --idioma "${3:-es}" "Z:\\tmp\\docs\\$2.pdf"
  espera_titulo "$2.pdf - Pidi"; sleep 1
}
espera_aviso() { hay_color "${1:-el aviso sobre la página}" "$AVISO" 4000; }
firmado() { for _ in $(seq 150); do [ "$(titulo)" = "$1.pdf - Pidi" ] && return; sleep 0.1; done; falla "no se abrió $1.pdf: «$(titulo)»"; }
# Los botones de la franja. El principal está siempre en la punta, y Cancelar, a su lado.
aprieta() { raton "$1" "${2:-122}"; xdotool click 1; sleep 0.2; }
con_telefono() { aprieta "${1:-835}"; }
con_tarjeta() { aprieta "${1:-943}"; }
abre_disenos() { aprieta 1096; }
mas_opciones() { aprieta 1290; }
intentos() { cat /autoridad/tarjeta/intentos 2>/dev/null || echo 3; }

firmar() {
  documento muestras/factura.pdf 'contrato ñandú №1'; tecla f; espera_aviso; foto firmar-colocando
  # Con el ratón: moverlo, y estirarlo por la esquina.
  cp /tmp/docs/*.pdf /tmp/original.pdf
  espera_pin_no; raton 1250 960; foto firmar-cursor 0; arrastra 1200 960 900 700; foto firmar-movido
  tecla Left Left Down shift+Right; foto firmar-flechas
  tecla Return; espera_pin primero; foto firmar-pin
  [ "$(intentos)" = 3 ] || falla 'usó el PIN antes de tiempo'
  # Cancelar vuelve a la página, y se puede seguir.
  tecla Escape; sin_pin cancelar; espera_aviso 'el aviso después de cancelar'; foto firmar-cancelado
  # También con la cruz, que la dibuja Pidi.
  tecla Return; espera_pin cruz; eval "$(xdotool getwindowgeometry --shell "$(hay_pin)")"
  raton $((X + WIDTH - 22)) $((Y + 16)); foto firmar-cruz 0.3; xdotool click 1; sin_pin 'la cruz'; espera_aviso 'el aviso después de cerrar'
  tecla Return; espera_pin segundo; tecla Return; foto firmar-sin-pin
  xdotool type 000000; foto firmar-escrito; tecla Return; sleep 2; foto firmar-pin-malo; [ "$(intentos)" = 2 ] || falla "el PIN malo gastó $((3 - $(intentos))) intentos"
  xdotool type 123456; tecla Return; foto firmar-avance 0.4; firmado 'contrato ñandú №1-firmado'; sin_pin firmado
  franja firmado "$VERDE"; foto firmar-listo 1
  cmp -s /tmp/original.pdf '/tmp/docs/contrato ñandú №1.pdf' || falla 'cambió el original'
  # Otra firma, sobre la copia, y guardada en otra carpeta.
  mkdir -p '/tmp/mis firmados'; tecla f; espera_aviso; raton 1180 800; tecla Return; espera_pin otra; tecla Tab; tecla Return; sleep 1.5; foto firmar-guardar-en
  tecla ctrl+a; xdotool type --delay 20 'Z:\tmp\mis firmados\dos firmas.pdf'; tecla Return; sleep 1; foto firmar-otra-carpeta
  # El cursor vuelve solo al PIN.
  xdotool type 123456; tecla Return; firmado 'dos firmas'; franja 'dos veces' "$VERDE"; foto firmar-dos 1
  cp '/tmp/mis firmados/dos firmas.pdf' /salida/firmados/; ls /tmp/docs | grep firmado-2 && falla 'la guardó donde no era'
  cp /tmp/docs/*-firmado*.pdf /salida/firmados/
  ls /tmp/docs /tmp/casa/.wine/drive_c/users/*/Temp 2>/dev/null; cierra
  sleep 1; pgrep -fa pidi-firma && falla 'el complemento quedó abierto'; true
}
espera_pin_no() { [ -z "$(hay_pin)" ] || falla 'pide el PIN antes de tiempo'; }

# Con el índice abierto: el aviso va donde se lo puso, y en la copia el índice sigue igual.
firmar_indice() {
  documento muestras/marcadores.pdf guia; tecla m m; sleep 0.8; tecla Down Down Down; tecla Left; tecla Return; sleep 0.5; tecla f; espera_aviso; foto firmar_indice-colocando
  arrastra 1330 960 1030 700; foto firmar_indice-movido; tecla Return; espera_pin indice; xdotool type 123456; tecla Return
  firmado guia-firmado; franja 'con índice' "$VERDE"; foto firmar_indice-listo 1; cp /tmp/docs/*-firmado*.pdf /salida/firmados/; cierra
}

# Las hojas giradas y las de otros tamaños: tiene que quedar donde se vio.
firmar_giradas() {
  local n
  documento muestras/tamanos.pdf hojas
  for n in 1 2 3 4; do
    tecla f; espera_aviso "hoja $n"; foto "firmar_giradas-$n-antes"; tecla Return; espera_pin "hoja $n"; xdotool type 123456; tecla Return
    if [ $n = 1 ]; then firmado hojas-firmado; else firmado "hojas-firmado-$n"; fi
    foto "firmar_giradas-$n-despues" 1.5; tecla Next Next; sleep 0.5; foto "firmar_giradas-$n-sigue" 0
  done
  cp /tmp/docs/*-firmado*.pdf /salida/firmados/; cierra
}

firmar_problemas() {
  # Sin tarjeta, y después aparece.
  touch /autoridad/tarjeta/sin-tarjeta; documento muestras/factura.pdf problemas; tecla f; foto firmar_problemas-sin-tarjeta 3
  rm /autoridad/tarjeta/sin-tarjeta; aprieta 1390; espera_aviso 'después de reintentar'
  # Anulado: no se llega a usar el PIN.
  echo revocado >/autoridad/modo; tecla Return; espera_pin anulado; xdotool type 123456; tecla Return; foto firmar_problemas-anulado 3; rm /autoridad/modo
  [ "$(intentos)" = 3 ] || falla 'usó el PIN con un certificado anulado'
  tecla Escape; sin_pin anulado
  # Se bloquea.
  echo 1 >/autoridad/tarjeta/intentos; tecla Escape; sleep 0.5; tecla f; espera_aviso; tecla Return; espera_pin ultimo; foto firmar_problemas-ultimo
  xdotool type 999999; tecla Return; foto firmar_problemas-bloqueada 3; [ "$(intentos)" = 0 ] || falla 'no llegó a la tarjeta'
  tecla Escape; sin_pin bloqueada; tecla Escape; sleep 0.5; tecla f; foto firmar_problemas-ya-bloqueada 3; tecla Escape; rm /autoridad/tarjeta/intentos
  # Cambió desde que se abrió.
  echo '% otra cosa' >>/tmp/docs/problemas.pdf; tecla f; foto firmar_problemas-cambio 2.5; tecla Escape; cierra
  documento muestras/sin-permisos.pdf protegido; tecla f; foto firmar_problemas-protegido 3
  # Con la búsqueda abierta, va debajo de la franja.
  tecla ctrl+f; foto firmar_problemas-buscar; tecla Escape; cierra
  ls /tmp/docs | grep firmado && falla 'quedó algo firmado'; true
}

# Con contraseña: no la vuelve a pedir ni para firmar ni para mostrar la copia, que la conserva.
firmar_clave() {
  documento muestras/protegido.pdf secreto; xdotool type pidi; tecla Return; sleep 1
  tecla f; espera_aviso; foto firmar_clave-colocando; tecla Return; espera_pin clave
  # La contraseña no se ve en la orden de ningún programa.
  local ordenes; ordenes=$(cat /proc/[0-9]*/cmdline 2>/dev/null | tr '\0' '\n')
  [[ $ordenes == *pidi-firma.exe* ]] || falla 'no se vio la orden del complemento'
  [[ $'\n'$ordenes$'\n' == *$'\npidi\n'* ]] && falla 'la contraseña está en la orden'
  xdotool type 123456; tecla Return; firmado secreto-firmado; franja 'con contraseña' "$VERDE"; foto firmar_clave-listo 1
  tecla f; espera_aviso 'otra vez'; raton 1180 800; tecla Return; espera_pin otra; xdotool type 123456; tecla Return
  firmado secreto-firmado-2; franja 'dos veces' "$VERDE"; foto firmar_clave-dos 1
  # Con el teléfono no se puede: lo dice, y se sigue con la tarjeta.
  tecla f; espera_aviso; con_telefono; foto firmar_clave-telefono 2; cierra
  cp /tmp/docs/*-firmado*.pdf /salida/firmados/
  # La copia sigue pidiendo su contraseña.
  abre 'Z:\tmp\docs\secreto-firmado-2.pdf'; espera_titulo 'secreto-firmado-2.pdf - Pidi'; foto firmar_clave-pide 1.2
  xdotool type pidi; tecla Return; sleep 1; franja 'al volver a abrirla' "$VERDE"; foto firmar_clave-abierta; cierra
}

# En inglés, oscuro y con la pantalla más grande.
firmar_ingles() {
  wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 0 /f >/dev/null 2>&1
  wine reg add 'HKCU\Control Panel\Desktop' /v LogPixels /t REG_DWORD /d 144 /f >/dev/null 2>&1; wineserver -w
  documento muestras/informe.pdf report en; raton 900 500; xdotool click 3; foto firmar_ingles-menu; tecla Escape
  tecla s; espera_aviso; foto firmar_ingles-colocando; tecla Return; espera_pin ingles; foto firmar_ingles-pin
  echo 'sin sello' >/autoridad/modo; xdotool type 123456; tecla Return; foto firmar_ingles-sin-sello 4; rm /autoridad/modo
  xdotool type 123456; tecla Return; firmado report-firmado; foto firmar_ingles-listo 1.5; cp /tmp/docs/*-firmado*.pdf /salida/firmados/; cierra
}

# Con el teléfono: la autoridad hace de Agente GAUDI y aprueba sola al rato.
solicitudes() { ls -d /autoridad/gaudi/firma-* 2>/dev/null | wc -l; }
# Mientras va bien, lo dice la franja y no aparece ninguna ventana.
espera_copias() {
  for _ in $(seq 60); do [ "$(solicitudes)" = "$1" ] && break; sleep 0.1; done
  [ "$(solicitudes)" = "$1" ] || falla "$2: hay $(solicitudes) copias"; sleep 0.8; [ -z "$(hay_pin)" ] || falla "$2: apareció la ventana"
}
opciones() { mas_opciones; espera_pin "$1"; }
firmar_telefono() {
  touch /autoridad/tarjeta/sin-tarjeta; echo 'gaudi espera' >/autoridad/modo
  documento muestras/factura.pdf 'contrato ñandú'; cp /tmp/docs/*.pdf /tmp/original.pdf; tecla f; foto telefono-sin-tarjeta 3
  con_telefono 1040; espera_pin datos; foto telefono-datos
  # Solo el número, y los guiones salen solos. El nombre, porque en este equipo no hay ninguna firma digital.
  xdotool type --delay 20 10123; tecla Return; foto telefono-falta-numero; [ -n "$(hay_pin)" ] || falla 'aceptó media cédula'
  xdotool type --delay 20 0456789; foto telefono-cedula; tecla Return; foto telefono-pide-nombre; [ -n "$(hay_pin)" ] || falla 'no pidió el nombre'
  xdotool type andrea; tecla Return; foto telefono-falta-apellido; [ -n "$(hay_pin)" ] || falla 'aceptó un nombre sin apellido'
  xdotool type --delay 20 'andrea munoz'; tecla Return; sin_pin datos; [ "$(recordado Identificacion)" = 1-0123-0456 ] || falla 'guardó otra cédula'
  espera_aviso; foto telefono-colocando
  # Todavía no se aprueba: se puede cancelar, y corregir los datos.
  tecla Return; espera_copias 1 aprobar; foto telefono-esperando 1
  tecla Escape; sleep 0.5; espera_aviso 'el aviso después de cancelar'; foto telefono-cancelado; tecla Return; espera_copias 2 'otra vez'
  opciones corregir; foto telefono-opciones; tecla Tab; tecla Return; foto telefono-corregir 1; tecla Tab; xdotool type --delay 20 'Andrea Munoz Vega'; tecla Return; sin_pin corregir
  espera_aviso 'el aviso corregido'; foto telefono-corregido; tecla Return; espera_copias 3 tercera
  # Se aprueba: Pidi sigue solo.
  : >/autoridad/modo; firmado 'contrato ñandú-firmado'; sin_pin firmado; franja firmado "$VERDE"; foto telefono-listo 1
  case "$(recordado Nombre)" in ANDREA*VEGA) ;; *) falla "no aprendió el nombre: $(recordado Nombre)";; esac
  cmp -s /tmp/original.pdf '/tmp/docs/contrato ñandú.pdf' || falla 'cambió el original'
  # Quedan las dos que se cancelaron: GAUDI podría tenerlas abiertas.
  [ "$(solicitudes)" = 2 ] || falla "quedaron $(solicitudes) copias"
  # Ya firmado, con el teléfono no se puede; con la tarjeta sí. Y se acuerda de lo último que se usó.
  rm /autoridad/tarjeta/sin-tarjeta; tecla f; foto telefono-ya-firmado 2; con_tarjeta 1290; foto telefono-a-tarjeta 2
  tecla Return; espera_pin tarjeta; xdotool type 123456; tecla Return; firmado 'contrato ñandú-firmado-2'; franja 'de las dos formas' "$VERDE"
  cp /tmp/docs/*-firmado*.pdf /salida/firmados/; cierra; sleep 1; pgrep -fa pidi-firma && falla 'el complemento quedó abierto'; true
}
recordar() { wine reg add 'HKCU\Software\Pidi\Firma' /v "$1" /d "$2" /f >/dev/null 2>&1; }
recordado() { wine reg query 'HKCU\Software\Pidi\Firma' /v "$1" 2>/dev/null | tr -d '\r' | sed -n 's/.*REG_SZ *//p'; }
telefono_problemas() {
  recordar Medio telefono; recordar Nombre "$(printf 'Andrea Mu\u00f1oz Vega')"; recordar Tipo "$(printf 'C\u00e9dula')"; recordar Identificacion 1-0123-0456; wineserver -w
  # Lo que ya se escribió no se vuelve a pedir.
  documento muestras/factura.pdf report en; tecla s; espera_aviso; foto problemas-colocando
  touch /autoridad/gaudi/cerrado; tecla Return; espera_pin cerrado; foto problemas-sin-agente 2
  # La aprueba otra persona, y no se guarda.
  rm /autoridad/gaudi/cerrado; echo 'gaudi vecina' >/autoridad/modo; foto problemas-otra-persona 5; ls /tmp/docs | grep firmado && falla 'guardó la firma de otra persona'
  tecla Escape; sin_pin vecina; echo 'gaudi cambia' >/autoridad/modo; tecla Return; espera_pin cambia; foto problemas-cambiada 5
  ls /tmp/docs | grep firmado && falla 'guardó una copia cambiada'
  # Con la copia al lado, y habiéndola enviado otra vez.
  tecla Escape; sin_pin cambia; echo 'gaudi espera' >/autoridad/modo; tecla Return; sleep 1.5; opciones lado; tecla shift+Tab; tecla Return; foto problemas-otra-vez 1.5
  echo 'gaudi al lado' >/autoridad/modo; firmado report-firmado; sin_pin lado; cp /tmp/docs/*-firmado*.pdf /salida/firmados/
  # Su certificado trae otro apellido: Pidi lo corrige, y con aprobarla otra vez alcanza.
  cierra; echo 'gaudi otro nombre' >/autoridad/modo; documento muestras/factura.pdf apellido; tecla f; espera_aviso; tecla Return; espera_pin apellido
  foto problemas-otro-nombre 5; ls /tmp/docs | grep apellido-firmado && falla 'guardó un aviso con otro nombre'
  tecla Escape; sin_pin apellido; espera_aviso 'el aviso con el apellido nuevo'; foto problemas-nombre-nuevo; echo 'gaudi espera' >/autoridad/modo
  tecla Return; sleep 1.5; espera_pin_no; echo 'gaudi otro nombre' >/autoridad/modo; firmado apellido-firmado; sin_pin 'apellido firmado'; cp /tmp/docs/apellido-firmado.pdf /salida/firmados/
  # Se cierra Pidi mientras espera.
  cierra; echo 'gaudi espera' >/autoridad/modo; documento muestras/informe.pdf cierre; tecla f; espera_aviso; tecla Return; sleep 2; espera_pin_no; pkill -f 'pidi.exe' ; sleep 1.5; pgrep -fa pidi-firma && falla 'el complemento quedó abierto'; true
}

# La franja en cada paso, el diseño que se elige y cómo se acomoda en una ventana angosta.
firmar_franja() {
  recordar Medio telefono; recordar Nombre "$(printf 'Andrea Mu\u00f1oz Vega')"; recordar Tipo "$(printf 'C\u00e9dula')"; recordar Identificacion 1-0123-0456; wineserver -w
  documento muestras/factura.pdf franja; foto franja-antes; aprieta 1390 74; espera_aviso; foto franja-colocando 1.5
  # Los doce, con los datos de quien firma. Elegir uno no cierra el panel, y se recuerda.
  abre_disenos; foto franja-disenos 1; aprieta 1190 330; foto franja-mandelbrot 1; [ "$(recordado Diseno)" = mandelbrot ] || falla "recordó «$(recordado Diseno)»"
  # Con el teclado: se abre con la barra espaciadora, las flechas cambian y Escape cierra solo el panel.
  raton 700 600; tecla Escape; foto franja-cerrado; for _ in $(seq 10); do tecla Tab; done; foto franja-foco 0
  tecla space; tecla Right; foto franja-flecha 1; [ "$(recordado Diseno)" = julia ] || falla "con la flecha recordó «$(recordado Diseno)»"
  tecla Escape; tecla shift+Tab; tecla Escape; sleep 0.5; foto franja-termina
  # Se firma con el que se eligió, y la próxima vez empieza con ese.
  tecla f; foto franja-recordado 2.5; tecla Return; firmado franja-firmado; franja firmado "$VERDE"; foto franja-firmado 1
  # Ya tiene una firma: mientras se agrega otra, su franja deja el lugar, y después vuelve.
  tecla f; foto franja-otra 2; con_tarjeta 1290; foto franja-tarjeta 2.5; tecla Return; espera_pin tarjeta; foto franja-pin; tecla Escape; sin_pin tarjeta
  tecla Escape; sleep 0.5; franja 'al dejar de firmar' "$VERDE"; foto franja-vuelve
  cp /tmp/docs/*-firmado.pdf /salida/firmados/; cierra
}

# La firma manuscrita: dibujada, escrita y de una imagen. Guardarla la elige, y después se puede cambiar o quitar.
hay_mia() { xdotool search --onlyvisible --name '^(Mi firma|My signature)$' 2>/dev/null | head -1; }
espera_mia() {
  for _ in $(seq 60); do [ -n "$(hay_mia)" ] && { sleep 0.6; eval "$(xdotool getwindowgeometry --shell "$(hay_mia)")"; return; }; sleep 0.1; done
  falla "$1: no aparece la ventana de la firma"
}
sin_mia() { for _ in $(seq 60); do [ -z "$(hay_mia)" ] && return; sleep 0.1; done; falla "$1: la ventana de la firma sigue ahí"; }
# Contando desde la esquina de esa ventana.
en_mia() { raton $((X + $1)) $((Y + $2)); xdotool click 1; sleep 0.2; }
garabato() {
  raton $((X + 90)) $((Y + 200)); xdotool mousedown 1
  python3 -c '
import math
for i in range(70):
    print(int(90 + i * 5.2), int(180 - 45 * math.sin(i / 4) * math.exp(-i / 90)))' | while read -r a b; do xdotool mousemove $((X + a)) $((Y + b)); sleep 0.01; done
  xdotool mouseup 1; sleep 0.3
}
guardar_mia() { en_mia 491 515; sin_mia "$1"; }
firmar_mia() {
  local png
  documento muestras/factura.pdf mia; tecla f; espera_aviso; abre_disenos; foto mia-panel 1.5
  # Sin haberla cargado, su lugar también abre la ventana. Vacía no se puede guardar.
  aprieta 1030 540; espera_mia lugar; en_mia 491 515; sleep 0.3; [ -n "$(hay_mia)" ] || falla 'guardó una firma vacía'
  tecla Escape; sin_mia cancelar; [ -z "$(recordado Diseno)" ] || falla 'cancelar eligió un diseño'
  aprieta 1185 575; espera_mia crear; foto mia-vacia; garabato; garabato; tecla ctrl+z; foto mia-dibujada 1.2; guardar_mia dibujada
  [ "$(recordado Diseno)" = mifirma ] || falla "recordó «$(recordado Diseno)»"
  png=$(ls /tmp/casa/.wine/drive_c/users/*/AppData/Local/Pidi/Firma/mi-firma.png) || falla 'no la guardó'
  foto mia-elegida 1.5; hay_color 'la tinta azul en la página' '27 63 148' 15
  # No tiene fondo: donde no hay tinta se ve la página, igual que después de firmar.
  tecla Escape; arrastra 1095 955 900 330; foto mia-encima; hay_color 'la página detrás de la firma' '255 0 255' 6000; arrastra 900 330 1095 955
  # Se firma con ella, y la próxima vez empieza con ella.
  tecla Return; espera_pin mia; xdotool type 123456; tecla Return; firmado mia-firmado; franja firmado "$VERDE"; foto mia-firmado 1
  hay_color 'la tinta en la copia' '27 63 148' 15; tecla f; foto mia-otra-vez 2.5; hay_color 'la recuerda' '27 63 148' 15
  # Escrita. Cancelar no cambia la guardada.
  cp "$png" /tmp/antes.png; abre_disenos; aprieta 1185 575; espera_mia cambiar; foto mia-guardada 1
  en_mia 459 65; foto mia-escrita 1.5; en_mia 315 276; en_mia 506 276; en_mia 498 362; en_mia 401 426; foto mia-escrita-otra 1.5
  en_mia 378 515; sin_mia 'cancelar otra vez'; cmp -s "$png" /tmp/antes.png || falla 'cancelar cambió la firma'
  # De una imagen: una muy chica no sirve y lo dice; una foto sobre papel, sí.
  convert -size 300x100 xc:white /tmp/chica.png
  convert -size 1400x600 xc:'#fdfcf8' -stroke '#701010' -strokewidth 14 -fill none -draw 'bezier 200,400 400,0 600,700 800,250' -draw 'line 750,300 1200,260' /tmp/foto.jpg
  aprieta 1185 575; espera_mia subir
  for f in chica.png foto.jpg; do en_mia 98 276; sleep 1.5; xdotool type "Z:\\tmp\\$f"; tecla Return; foto "mia-$f" 2; done
  guardar_mia subida; cmp -s "$png" /tmp/antes.png && falla 'no guardó la imagen'; foto mia-de-imagen 1.5
  tecla Escape; tecla Return; espera_pin imagen; xdotool type 123456; tecla Return; firmado mia-firmado-2
  # Al quitarla no queda nada, y vuelve el primer diseño.
  tecla f; espera_pin_no; sleep 2; abre_disenos; aprieta 1185 575; espera_mia quitar; en_mia 88 515; sin_mia quitar; espera_aviso 'el primer diseño'
  foto mia-quitada 1; [ "$(recordado Diseno)" = roseta ] || falla "después de quitarla recordó «$(recordado Diseno)»"
  ls "$(dirname "$png")" | grep . && falla 'quedó la imagen'; cp /tmp/docs/*-firmado*.pdf /salida/firmados/; tecla Escape; cierra
}

# La misma ventana en inglés, oscura y con la pantalla más grande, y solo con el teclado.
mia_ingles() {
  wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 0 /f >/dev/null 2>&1
  wine reg add 'HKCU\Control Panel\Desktop' /v LogPixels /t REG_DWORD /d 144 /f >/dev/null 2>&1; wineserver -w
  documento muestras/factura.pdf mine en; tecla s; espera_aviso; raton 700 700
  for _ in $(seq 10); do tecla Tab; done; tecla space; tecla shift+Tab; foto mia_ingles-panel 1
  for _ in $(seq 14); do tecla Tab; done; foto mia_ingles-foco 0; tecla space; espera_mia ingles; foto mia_ingles-vacia
  tecla Tab Tab Tab; tecla space; foto mia_ingles-escrita 1.5; tecla Tab; tecla ctrl+a; xdotool type --delay 20 'Andrea M.'; foto mia_ingles-corta 1.5
  tecla Return; sin_mia ingles; foto mia_ingles-elegida 1.5; [ "$(recordado Diseno)" = mifirma ] || falla 'no la guardó con el teclado'; cierra
}

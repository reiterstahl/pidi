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
  tecla Return; espera_pin segundo; tecla Return; foto firmar-sin-pin
  xdotool type 000000; foto firmar-escrito; tecla Return; sleep 2; foto firmar-pin-malo; [ "$(intentos)" = 2 ] || falla "el PIN malo gastó $((3 - $(intentos))) intentos"
  xdotool type 123456; tecla Return; foto firmar-avance 0.4; firmado 'contrato ñandú №1-firmado'; sin_pin firmado
  franja firmado "$VERDE"; foto firmar-listo 1
  cmp -s /tmp/original.pdf '/tmp/docs/contrato ñandú №1.pdf' || falla 'cambió el original'
  # Otra firma, sobre la copia.
  tecla f; espera_aviso; raton 1180 800; tecla Return; espera_pin otra; xdotool type 123456; tecla Return
  firmado 'contrato ñandú №1-firmado-2'; franja 'dos veces' "$VERDE"; foto firmar-dos 1
  cp /tmp/docs/*-firmado*.pdf /salida/firmados/
  ls /tmp/docs /tmp/casa/.wine/drive_c/users/*/Temp 2>/dev/null; cierra
  sleep 1; pgrep -fa pidi-firma && falla 'el complemento quedó abierto'; true
}
espera_pin_no() { [ -z "$(hay_pin)" ] || falla 'pide el PIN antes de tiempo'; }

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
  rm /autoridad/tarjeta/sin-tarjeta; raton 1155 118; xdotool click 1; espera_aviso 'después de reintentar'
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
  # Con la búsqueda abierta, el panel va debajo.
  tecla ctrl+f; foto firmar_problemas-buscar; tecla Escape; cierra
  ls /tmp/docs | grep firmado && falla 'quedó algo firmado'; true
}

# En inglés, oscuro y con la pantalla más grande.
firmar_ingles() {
  wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 0 /f >/dev/null 2>&1
  wine reg add 'HKCU\Control Panel\Desktop' /v LogPixels /t REG_DWORD /d 144 /f >/dev/null 2>&1; wineserver -w
  documento muestras/informe.pdf report en; raton 900 500; xdotool click 3; foto firmar_ingles-menu; tecla Escape
  tecla f; espera_aviso; foto firmar_ingles-colocando; tecla Return; espera_pin ingles; foto firmar_ingles-pin
  echo 'sin sello' >/autoridad/modo; xdotool type 123456; tecla Return; foto firmar_ingles-sin-sello 4; rm /autoridad/modo
  xdotool type 123456; tecla Return; firmado report-firmado; foto firmar_ingles-listo 1.5; cp /tmp/docs/*-firmado*.pdf /salida/firmados/; cierra
}

# Con el teléfono: la autoridad hace de Agente GAUDI y aprueba sola al rato.
con_telefono() { raton 1263 122; xdotool click 1; }
solicitudes() { ls -d /autoridad/gaudi/firma-* 2>/dev/null | wc -l; }
firmar_telefono() {
  touch /autoridad/tarjeta/sin-tarjeta; echo 'gaudi espera' >/autoridad/modo
  documento muestras/factura.pdf 'contrato ñandú'; cp /tmp/docs/*.pdf /tmp/original.pdf; tecla f; foto telefono-sin-tarjeta 3
  con_telefono; espera_pin datos; foto telefono-datos
  # Solo el número, y los guiones salen solos. El nombre, porque en este equipo no hay ninguna firma digital.
  xdotool type --delay 20 10123; tecla Return; foto telefono-falta-numero; [ -n "$(hay_pin)" ] || falla 'aceptó media cédula'
  xdotool type --delay 20 0456789; foto telefono-cedula; tecla Return; foto telefono-pide-nombre; [ -n "$(hay_pin)" ] || falla 'no pidió el nombre'
  xdotool type andrea; tecla Return; foto telefono-falta-apellido; [ -n "$(hay_pin)" ] || falla 'aceptó un nombre sin apellido'
  xdotool type --delay 20 'andrea munoz'; tecla Return; sin_pin datos; [ "$(recordado Identificacion)" = 1-0123-0456 ] || falla 'guardó otra cédula'
  espera_aviso; foto telefono-colocando
  # Todavía no se aprueba: se puede cancelar, y corregir los datos.
  tecla Return; espera_pin aprobar; foto telefono-esperando 2; [ "$(solicitudes)" = 1 ] || falla "hay $(solicitudes) copias"
  tecla Escape; sin_pin cancelar; espera_aviso 'el aviso después de cancelar'; tecla Return; espera_pin 'otra vez'; sleep 1.5
  tecla Tab; tecla Return; foto telefono-corregir 1; tecla Tab; xdotool type --delay 20 'Andrea Munoz Vega'; tecla Return; sin_pin corregir
  espera_aviso 'el aviso corregido'; foto telefono-corregido; tecla Return; espera_pin tercera; sleep 1
  # Se aprueba: Pidi sigue solo.
  : >/autoridad/modo; firmado 'contrato ñandú-firmado'; sin_pin firmado; franja firmado "$VERDE"; foto telefono-listo 1
  case "$(recordado Nombre)" in ANDREA*VEGA) ;; *) falla "no aprendió el nombre: $(recordado Nombre)";; esac
  cmp -s /tmp/original.pdf '/tmp/docs/contrato ñandú.pdf' || falla 'cambió el original'
  # Quedan las dos que se cancelaron: GAUDI podría tenerlas abiertas.
  [ "$(solicitudes)" = 2 ] || falla "quedaron $(solicitudes) copias"
  # Ya firmado, con el teléfono no se puede; con la tarjeta sí. Y se acuerda de lo último que se usó.
  rm /autoridad/tarjeta/sin-tarjeta; tecla f; foto telefono-ya-firmado 2; raton 1262 160; xdotool click 1; foto telefono-a-tarjeta 2
  tecla Return; espera_pin tarjeta; xdotool type 123456; tecla Return; firmado 'contrato ñandú-firmado-2'; franja 'de las dos formas' "$VERDE"
  cp /tmp/docs/*-firmado*.pdf /salida/firmados/; cierra; sleep 1; pgrep -fa pidi-firma && falla 'el complemento quedó abierto'; true
}
recordar() { wine reg add 'HKCU\Software\Pidi\Firma' /v "$1" /d "$2" /f >/dev/null 2>&1; }
recordado() { wine reg query 'HKCU\Software\Pidi\Firma' /v "$1" 2>/dev/null | tr -d '\r' | sed -n 's/.*REG_SZ *//p'; }
telefono_problemas() {
  recordar Medio telefono; recordar Nombre "$(printf 'Andrea Mu\u00f1oz Vega')"; recordar Tipo "$(printf 'C\u00e9dula')"; recordar Identificacion 1-0123-0456; wineserver -w
  # Lo que ya se escribió no se vuelve a pedir.
  documento muestras/factura.pdf report en; tecla f; espera_aviso; foto problemas-colocando
  touch /autoridad/gaudi/cerrado; tecla Return; espera_pin cerrado; foto problemas-sin-agente 2
  # La aprueba otra persona, y no se guarda.
  rm /autoridad/gaudi/cerrado; echo 'gaudi vecina' >/autoridad/modo; foto problemas-otra-persona 5; ls /tmp/docs | grep firmado && falla 'guardó la firma de otra persona'
  tecla Escape; sin_pin vecina; echo 'gaudi cambia' >/autoridad/modo; tecla Return; espera_pin cambia; foto problemas-cambiada 5
  ls /tmp/docs | grep firmado && falla 'guardó una copia cambiada'
  # Con la copia al lado, y habiéndola enviado otra vez.
  tecla Escape; sin_pin cambia; echo 'gaudi espera' >/autoridad/modo; tecla Return; espera_pin lado; sleep 1.5; tecla shift+Tab; tecla Return; foto problemas-otra-vez 1.5
  echo 'gaudi al lado' >/autoridad/modo; firmado report-firmado; sin_pin lado; cp /tmp/docs/*-firmado*.pdf /salida/firmados/
  # Su certificado trae otro apellido: Pidi lo corrige, y con aprobarla otra vez alcanza.
  cierra; echo 'gaudi otro nombre' >/autoridad/modo; documento muestras/factura.pdf apellido; tecla f; espera_aviso; tecla Return; espera_pin apellido
  foto problemas-otro-nombre 5; ls /tmp/docs | grep apellido-firmado && falla 'guardó un aviso con otro nombre'
  tecla Escape; sin_pin apellido; espera_aviso 'el aviso con el apellido nuevo'; foto problemas-nombre-nuevo; echo 'gaudi espera' >/autoridad/modo
  tecla Return; espera_pin 'apellido otra vez'; echo 'gaudi otro nombre' >/autoridad/modo; firmado apellido-firmado; sin_pin 'apellido firmado'; cp /tmp/docs/apellido-firmado.pdf /salida/firmados/
  # Se cierra Pidi mientras espera.
  cierra; echo 'gaudi espera' >/autoridad/modo; documento muestras/informe.pdf cierre; tecla f; espera_aviso; tecla Return; espera_pin cierre
  sleep 1; pkill -f 'pidi.exe' ; sleep 1.5; pgrep -fa pidi-firma && falla 'el complemento quedó abierto'; true
}

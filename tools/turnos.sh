# Para no dejar sin memoria al equipo, que se comparte con otras cosas: el 26/12/2026, cinco compilaciones a la vez
# lo reiniciaron. Antes de lanzar un contenedor en segundo plano, `turno <cuántos a la vez> <MB que puede usar>`
# espera a que haya lugar y deja siempre 3 GB libres.
libre() { awk '/^MemAvailable/ {print int($2 / 1024)}' /proc/meminfo; }
turno() {
  local n
  while n=$(jobs -rp | wc -l); ((n > 0 && (n >= $1 || $(libre) < $2 + 3000))); do wait -n; done
  (($(libre) >= $2 + 3000)) || { echo "Hay solo $(libre) MB libres: mejor no seguir."; exit 1; }
}
# Si igual faltara, que Linux corte el contenedor y no otra cosa.
CUIDADO=(--oom-score-adj=1000)
# El Docker de GitHub bloquea una llamada antigua (`socketcall`) que la parte de 32 bits de Wine necesita para arrancar.
# Se levanta el filtro solo ahí, donde el equipo entero se descarta al terminar.
PARA_WINE=(); [[ ${RUNNER_ENVIRONMENT:-} != github-hosted ]] || PARA_WINE=(--security-opt seccomp=unconfined)
# Docker no arranca si se le piden más núcleos de los que hay, y los equipos de GitHub tienen dos.
nucleos() { local hay; hay=$(nproc); echo $(($1 < hay ? $1 : hay)); }
# La fecha que queda dentro de los programas es la del último cambio, y no la de compilar: así, el mismo código da
# siempre el mismo archivo, y cualquiera puede comprobar de dónde salió.
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || echo 0)}

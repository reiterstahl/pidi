package com.centeran.pidi

import android.app.Activity
import android.app.Instrumentation
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.ActivityInfo
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.MotionEvent.PointerCoords
import android.view.MotionEvent.PointerProperties
import kotlin.math.abs

/** Usa Pidi como una persona, con dedos de verdad para Android. La corre `tools/probar-android.sh`. */
class Pruebas : Instrumentation() {
    private lateinit var p: Principal
    private val mal = ArrayList<String>()

    override fun onCreate(con: Bundle?) {
        super.onCreate(con)
        start()
    }

    override fun onStart() {
        for ((nombre, escena) in listOf(
            "abrir y pellizcar" to ::pellizcar,
            "envión" to ::envion,
            "el riel" to ::riel,
            "girar" to ::girar,
            "elegir y copiar" to ::copiar,
            "enlaces" to ::enlaces,
            "contraseña" to ::clave,
            "lo que llega como un chorro" to ::chorro,
            "lo que no se abre" to ::rechazar,
            "una firma" to ::firma,
            "buscar" to ::buscar,
        )) {
            decir("== $nombre")
            try {
                escena()
            } catch (e: Throwable) {
                mal += "$nombre: $e"
                decir("✘ $nombre: ${e.stackTraceToString()}")
            }
            if (::p.isInitialized) runOnMainSync { p.finishAndRemoveTask() }
            waitForIdleSync()
        }
        decir(if (mal.isEmpty()) "TODO BIEN" else "FALLARON ${mal.size}")
        finish(if (mal.isEmpty()) Activity.RESULT_OK else Activity.RESULT_CANCELED, Bundle())
    }

    private fun decir(que: String) = sendStatus(0, Bundle().apply { putString(REPORT_KEY_STREAMRESULT, "$que\n") })

    private fun ver(que: String, bien: Boolean) {
        decir((if (bien) "✔ " else "✘ ") + que)
        if (!bien) mal += que
    }

    // --- Ayudas ----------------------------------------------------------------------------------

    private fun abrir(cual: String, pagina: Int = 1) {
        val i = Intent(Intent.ACTION_VIEW)
            .setDataAndType(Uri.parse("content://com.centeran.pidi.muestras/$cual"), "application/pdf")
            .setClass(targetContext, Principal::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_MULTIPLE_TASK)
        p = startActivitySync(i) as Principal
        if (pagina > 0) hasta("abre $cual") { estado().pagina == pagina && dibujada() }
    }

    private fun <T> alla(que: () -> T): T {
        var r: Result<T>? = null
        runOnMainSync { r = runCatching(que) }
        return r!!.getOrThrow()
    }

    private fun estado() = alla { p.doc.estado() }
    private fun ancho() = alla { p.doc.con { Nucleo.aLoAncho(it, p.hoja.height / 2f) } }
    private fun dibujada() = alla { p.hoja.todoDibujado() }

    private fun espera(segundos: Int = 10, listo: () -> Boolean): Boolean {
        val plazo = SystemClock.uptimeMillis() + segundos * 1000
        while (!listo()) {
            if (SystemClock.uptimeMillis() > plazo) return false
            SystemClock.sleep(30)
        }
        return true
    }

    private fun hasta(que: String, listo: () -> Boolean) = ver(que, espera(listo = listo))

    /** Lleva cada dedo de un punto al otro, en puntos de la hoja, a un ritmo de 8 milésimas. */
    private fun dedos(milesimas: Int, vararg caminos: List<Float>, sostener: Int = 0) {
        val esquina = IntArray(2)
        alla { p.hoja.getLocationOnScreen(esquina) }
        val quienes = Array(caminos.size) { n ->
            PointerProperties().apply { id = n; toolType = MotionEvent.TOOL_TYPE_FINGER }
        }
        val desde = SystemClock.uptimeMillis()
        fun mandar(que: Int, cuantos: Int, k: Float, cuando: Long) {
            val donde = Array(cuantos) { n ->
                val (x0, y0, x1, y1) = caminos[n]
                PointerCoords().apply {
                    x = esquina[0] + x0 + (x1 - x0) * k
                    y = esquina[1] + y0 + (y1 - y0) * k
                    pressure = 1f
                    size = 1f
                }
            }
            val e = MotionEvent.obtain(
                desde, cuando, que, cuantos, quienes, donde, 0, 0, 1f, 1f, 0, 0,
                InputDevice.SOURCE_TOUCHSCREEN, 0,
            )
            // Cada paso espera a que se atienda el anterior, y lleva la hora en que tendría que haber sido.
            uiAutomation.injectInputEvent(e, true)
        }
        mandar(MotionEvent.ACTION_DOWN, 1, 0f, desde)
        for (n in 1 until caminos.size) {
            mandar(MotionEvent.ACTION_POINTER_DOWN or (n shl MotionEvent.ACTION_POINTER_INDEX_SHIFT), n + 1, 0f, desde + n)
        }
        if (sostener > 0) SystemClock.sleep(sostener.toLong())
        val pasos = milesimas / 8
        val arranca = desde + sostener
        for (i in 1..pasos) {
            val cuando = arranca + i * 8L
            SystemClock.sleep((cuando - SystemClock.uptimeMillis()).coerceAtLeast(0))
            mandar(MotionEvent.ACTION_MOVE, caminos.size, i.toFloat() / pasos, cuando)
        }
        val fin = arranca + milesimas + 1L
        for (n in caminos.size - 1 downTo 1) {
            mandar(MotionEvent.ACTION_POINTER_UP or (n shl MotionEvent.ACTION_POINTER_INDEX_SHIFT), n + 1, 1f, fin)
        }
        mandar(MotionEvent.ACTION_UP, 1, 1f, fin)
        waitForIdleSync()
    }

    private fun tocar(x: Float, y: Float) = dedos(16, listOf(x, y, x, y))

    /** Seguidos, sin esperar a que la pantalla termine con el primero. */
    private fun dosToques(x: Float, y: Float) {
        val esquina = IntArray(2)
        alla { p.hoja.getLocationOnScreen(esquina) }
        val desde = SystemClock.uptimeMillis()
        for (n in 0L..1L) for ((que, a) in listOf(MotionEvent.ACTION_DOWN to 0L, MotionEvent.ACTION_UP to 20L)) {
            val e = MotionEvent.obtain(
                desde + n * 100, desde + n * 100 + a, que, esquina[0] + x, esquina[1] + y, 0,
            )
            e.source = InputDevice.SOURCE_TOUCHSCREEN
            uiAutomation.injectInputEvent(e, false)
        }
        waitForIdleSync()
    }

    /** Un punto de la primera página, contado en puntos de la hoja, llevado a la pantalla. */
    private fun enHoja(x: Float, y: Float) = alla {
        val v = p.doc.con(Nucleo::pintar)
        val k = v[3] / HOJA
        v[1] + x * k to v[2] + y * k
    }

    // --- Escenas ---------------------------------------------------------------------------------

    private fun pellizcar() {
        abrir("archivo/informe.pdf")
        ver("abre a todo el ancho (${ancho()})", abs(ancho() - 1) < 0.01)
        val (w, h) = p.hoja.width.toFloat() to p.hoja.height.toFloat()
        // Android empieza a contar cuando ya están a unos centímetros, y un equipo lento se saltea pasos.
        dedos(600, listOf(w * .4f, h * .4f, w * .1f, h * .1f), listOf(w * .6f, h * .6f, w * .9f, h * .9f))
        val cerca = ancho()
        ver("dos dedos que se separan acercan ($cerca)", cerca > 1.4)
        hasta("y se dibuja de nuevo, nítida", ::dibujada)
        repeat(2) {
            dedos(240, listOf(w * .1f, h * .3f, w * .45f, h * .5f), listOf(w * .9f, h * .7f, w * .55f, h * .5f))
        }
        ver("al juntarlos no queda más chica que la hoja entera (${ancho()})", ancho() in 0.9f..1.01f)
        alla { p.doc.con { Nucleo.acercar(it, 1 / Nucleo.aLoAncho(it, h / 2), w / 2, h / 2) } }
        val (x, y) = w / 2 to h / 2
        dosToques(x, y)
        ver("dos toques acercan", espera { ancho() > 2.4 })
        SystemClock.sleep(400)
        dosToques(x, y)
        hasta("y otros dos vuelven") { abs(ancho() - 1) < 0.01 }
    }

    private fun envion() {
        abrir("archivo/largo.pdf")
        val (w, h) = p.hoja.width.toFloat() to p.hoja.height.toFloat()
        dedos(120, listOf(w / 2, h * .8f, w / 2, h * .3f))
        SystemClock.sleep(1500)
        val lejos = estado().pagina
        ver("sigue sola al levantar el dedo (página $lejos)", lejos >= 3)
        dedos(120, listOf(w / 2, h * .8f, w / 2, h * .3f))
        SystemClock.sleep(100)
        tocar(w / 2, h / 2)
        val antes = alla { p.doc.con(Nucleo::pintar)[2] }
        SystemClock.sleep(400)
        ver("un toque la detiene", antes == alla { p.doc.con(Nucleo::pintar)[2] })
        hasta("y queda todo dibujado", ::dibujada)
    }

    private fun riel() {
        abrir("archivo/largo.pdf")
        val (w, h) = p.hoja.width.toFloat() to p.hoja.height.toFloat()
        dedos(160, listOf(w / 2, h * .6f, w / 2, h * .5f), sostener = 0)
        dedos(400, listOf(w - 12, 40f, w - 12, h - 4))
        ver("arrastrado hasta abajo, va a la última (${estado().pagina})", estado().pagina == 800)
        hasta("y se dibuja", ::dibujada)
    }

    private fun girar() {
        abrir("archivo/informe.pdf")
        alla { p.doc.con { Nucleo.saltar(it, 5) } }
        hasta("va a la 5") { estado().pagina == 5 && dibujada() }
        for (como in listOf(ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE, ActivityInfo.SCREEN_ORIENTATION_PORTRAIT)) {
            val antes = p.hoja.width
            alla { p.requestedOrientation = como }
            hasta("gira") { p.hoja.width != antes && dibujada() }
            ver("sigue en la 5 (${estado().pagina}) y a todo el ancho (${ancho()})",
                estado().pagina == 5 && abs(ancho() - 1) < 0.01)
        }
        // Lo mismo que hace Android al cambiar de tema.
        val (vieja, doc) = p to p.doc
        val otra = addMonitor(Principal::class.java.name, null, false)
        alla { vieja.recreate() }
        p = otra.waitForActivityWithTimeout(5000) as Principal
        removeMonitor(otra)
        hasta("con la pantalla armada otra vez, sigue el mismo documento") {
            p !== vieja && p.doc === doc && estado().pagina == 5 && dibujada()
        }
    }

    private fun copiar() {
        abrir("archivo/enlaces.pdf")
        SystemClock.sleep(300)
        val (x, y) = enHoja(80f, 96f)
        dedos(80, listOf(x, y, x + 60, y), sostener = 700)
        ver("mantener el dedo elige", alla { p.doc.con(Nucleo::haySeleccion) })
        alla { p.doc.con(Nucleo::copiar) }
        val c = targetContext.getSystemService(ClipboardManager::class.java)
        fun hay() = alla { c.primaryClip?.getItemAt(0)?.text?.toString().orEmpty() }
        hasta("y se copia") { hay().startsWith("Una página") || hay().startsWith("página") }
        decir("   «${hay()}»")
        val (vx, vy) = enHoja(300f, 700f)
        tocar(vx, vy)
        hasta("un toque afuera lo suelta") { !alla { p.doc.con(Nucleo::haySeleccion) } }
    }

    private fun enlaces() {
        abrir("archivo/enlaces.pdf")
        SystemClock.sleep(300)
        val (x, y) = enHoja(70f, 96f)
        tocar(x, y)
        hasta("el de la web pregunta antes") { !p.hasWindowFocus() }
        sendKeyDownUpSync(KeyEvent.KEYCODE_BACK)
        hasta("y se puede cancelar") { p.hasWindowFocus() }
        val (px, py) = enHoja(70f, 186f)
        tocar(px, py)
        hasta("el de adentro va a la página 3") { estado().pagina == 3 }
    }

    private fun clave() {
        abrir("archivo/protegido.pdf", 0)
        hasta("la pide") { alla { p.doc.texto(Documento.AVISO) } == "clave" }
        alla { p.doc.con { Nucleo.entrar(it, "mala") } }
        hasta("rechaza la que no es") { alla { p.doc.texto(Documento.AVISO) } == "mala" }
        alla { p.doc.con { Nucleo.entrar(it, "pidi") } }
        hasta("y abre con la correcta") { estado().pagina == 1 && dibujada() }
    }

    private fun chorro() {
        abrir("chorro/informe.pdf")
        ver("no deja copias en el teléfono", copias().isEmpty())
        // Si Android cierra a Pidi a medio recibir, lo que tenga nombre en ese momento queda guardado.
        abrir("lento/informe.pdf", 0)
        var guardado = 0L
        hasta("abre uno que llega de a poco") {
            guardado = maxOf(guardado, copias().maxOfOrNull { it.length() } ?: 0)
            estado().pagina == 1 && dibujada()
        }
        ver("ni a medio recibir ($guardado bytes)", guardado == 0L)
    }

    private fun copias() = targetContext.cacheDir.listFiles().orEmpty().filter { it.name.startsWith("pidi") }

    private fun firma() {
        abrir("archivo/firmas/valida.pdf")
        hasta("avisa que trae una firma") { alla { p.franja.isShown && p.franja.height > 0 } }
        ver("arriba de la hoja, sin taparla", alla { p.franja.bottom <= (p.hoja.parent as View).top })
        abrir("archivo/enlaces.pdf")
        ver("y si no trae, no dice nada", alla { !p.franja.isShown })
    }

    private fun rechazar() {
        for (n in listOf("danado", "vacio")) {
            abrir("archivo/$n.pdf", 0)
            hasta("$n.pdf: lo dice") { alla { p.doc.texto(Documento.AVISO) }.startsWith("fallo") }
            runOnMainSync { p.finishAndRemoveTask() }
        }
        val suyo = Uri.fromFile(targetContext.filesDir.resolve("algo.pdf").apply { writeText("%PDF-1.4") })
        ver("no abre archivos de Pidi que le pida otro", recibir(targetContext, suyo) == null)
        ver("no falla si el otro no contesta", recibir(targetContext, Uri.parse("content://no.existe/1")) == null)
    }

    private fun buscar() {
        abrir("archivo/informe.pdf")
        alla { p.doc.con { Nucleo.buscar(it, "documento") } }
        hasta("cuenta los resultados") { alla { p.doc.texto(Documento.CUENTA) }.contains("105") }
        repeat(20) { alla { p.doc.con { Nucleo.otroHallazgo(it, true) } } }
        hasta("va de uno a otro (${alla { p.doc.texto(Documento.CUENTA) }})") { estado().pagina > 1 && dibujada() }
    }

    private companion object {
        /** Lo que mide de ancho la hoja de las muestras. */
        const val HOJA = 595.28f
    }
}

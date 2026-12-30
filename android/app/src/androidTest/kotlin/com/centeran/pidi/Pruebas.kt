package com.centeran.pidi

import android.accessibilityservice.AccessibilityServiceInfo
import android.app.Activity
import android.app.Instrumentation
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Intent
import android.content.pm.ActivityInfo
import android.graphics.Bitmap
import android.graphics.Rect
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.system.Os
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.MotionEvent.PointerCoords
import android.view.MotionEvent.PointerProperties
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.TextView
import java.net.InetAddress
import java.net.ServerSocket
import kotlin.concurrent.thread
import kotlin.math.abs

/** Usa Pidi como una persona, con dedos de verdad para Android. La corre `tools/probar-android.sh`. */
class Pruebas : Instrumentation() {
    private lateinit var p: Principal
    private val mal = ArrayList<String>()

    /** Con `-e escena firma` corren solo las que lo digan en el nombre. */
    private var cual = ""

    override fun onCreate(con: Bundle?) {
        super.onCreate(con)
        cual = con?.getString("escena").orEmpty()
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
            "firmar con GAUDI" to ::firmarConGaudi,
            "el teclado" to ::teclado,
            "lo que vuelve de GAUDI" to ::vuelve,
            "la carpeta de GAUDI" to ::carpeta,
            "lo que no se puede firmar" to ::noSeFirma,
            "buscar" to ::buscar,
            "licencias" to ::licencias,
        ).filter { cual in it.first }) {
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
        hasta("de otra autoridad, no la da por buena") {
            alla { p.franja.tono == Franja.Tono.DUDA && "Ana Ejemplo" in p.franja.titulo.text }
        }
        conRaiz("firmas/raiz.cer")
        // Sin nadie que conteste.
        mirarFirma("valida", Franja.Tono.DUDA, R.string.sin_confirmar_titulo)
        val puerta = emisor()
        apretarOtraVez()
        for ((cual, tono, dice) in listOf(
            Triple("valida", Franja.Tono.BIEN, R.string.vale),
            Triple("anulada", Franja.Tono.MAL, R.string.alterada_titulo),
            Triple("largo-plazo", Franja.Tono.BIEN, R.string.vale),
            Triple("agregada", Franja.Tono.DUDA, R.string.agregada_titulo),
            Triple("vencida", Franja.Tono.DUDA, R.string.vencida_titulo),
            Triple("desconocida", Franja.Tono.DUDA, R.string.desconocida_titulo),
            Triple("alterada", Franja.Tono.MAL, R.string.alterada_titulo),
        )) {
            alla { p.finishAndRemoveTask() }
            mirarFirma(cual, tono, dice)
        }
        puerta.close()
        abrir("archivo/enlaces.pdf")
        ver("y si no trae, no dice nada", alla { !p.franja.isShown })
    }

    private fun mirarFirma(cual: String, tono: Franja.Tono, dice: Int) {
        abrir("archivo/firmas/$cual.pdf")
        hasta("$cual: el color que va") { alla { p.franja.tono == tono && p.doc.comprobacion?.consultando == false } }
        foto("firma-$cual-$tono")
        alla { p.franja.performClick() }
        hasta("$cual: y lo explica") { dicePanel(dice) }
        foto("firma-$cual-$tono-detalle")
    }

    /** Con el detalle de una firma sin confirmar a la vista. */
    private fun apretarOtraVez() {
        apretar(R.string.preguntar_otra_vez)
        hasta("si el emisor contesta después, pasa a verde") { alla { p.franja.tono } == Franja.Tono.BIEN }
    }

    /** Hace de emisor de los certificados de prueba, que traen esta dirección. Solo entrega las listas de anulados. */
    private fun emisor(): ServerSocket {
        val puerta = ServerSocket(47611, 8, InetAddress.getByName("127.0.0.1"))
        thread {
            while (!puerta.isClosed) {
                val c = runCatching(puerta::accept).getOrNull() ?: break
                c.use {
                    val pide = it.getInputStream().bufferedReader()
                    val cual = pide.readLine().orEmpty().split(' ', '/').getOrElse(2) { "" }
                    while (!pide.readLine().isNullOrEmpty()) continue
                    val datos = runCatching { context.assets.open("firmas/$cual").use { a -> a.readBytes() } }.getOrDefault(ByteArray(0))
                    it.getOutputStream().apply {
                        write("HTTP/1.1 200 OK\r\nContent-Length: ${datos.size}\r\nConnection: close\r\n\r\n".toByteArray())
                        write(datos)
                        flush()
                    }
                }
            }
        }
        return puerta
    }

    // --- Firmar ----------------------------------------------------------------------------------

    /** La raíz de la autoridad de mentira: la biblioteca de las pruebas la acepta, la que se entrega no. */
    private fun conGaudi() {
        Firmar.GAUDI = context.packageName
        conRaiz("gaudi/raiz.cer")
    }

    private fun conRaiz(cual: String) {
        val raiz = targetContext.cacheDir.resolve("raiz.cer")
        context.assets.open(cual).use { de -> raiz.outputStream().use(de::copyTo) }
        Os.setenv("PIDI_PRUEBA_RAIZ", raiz.path, true)
        // Con esta, la consulta puede ir a una dirección de adentro del teléfono.
        Os.setenv("PIDI_PRUEBA_TSA", "http://127.0.0.1:47611/tsa", true)
    }

    private fun textos(v: View): List<TextView> = when (v) {
        is TextView -> listOf(v)
        is ViewGroup -> (0 until v.childCount).flatMap { textos(v.getChildAt(it)) }
        else -> emptyList()
    }

    private fun enElPanel() = alla {
        p.firmar.panel?.takeIf { it.isShowing }?.let { textos(it.lugar) }.orEmpty().filter { it.isShown }
    }

    private fun dicePanel(que: Int) = enElPanel().any { it.text.toString() == targetContext.getString(que) }

    /** Toca lo que diga eso, en el panel o al pie. */
    private fun apretar(que: Int) {
        val dice = targetContext.getString(que)
        val v = enElPanel().find { it.text.toString() == dice }
            ?: alla { textos(p.pie).find { it.isShown && it.text.toString() == dice } }
            ?: throw IllegalStateException("no está «$dice»")
        alla { v.performClick() }
        waitForIdleSync()
    }

    private fun foto(nombre: String) {
        SystemClock.sleep(450)
        val a = targetContext.getExternalFilesDir(null)!!.resolve("$nombre.png")
        a.outputStream().use { uiAutomation.takeScreenshot().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun recibida(cual: String) =
        targetContext.contentResolver.openInputStream(Uri.parse("content://com.centeran.pidi.muestras/archivo/$cual"))!!
            .use { it.readBytes() }

    private fun donde() = alla { p.hoja.dondeLaSena()!! }

    private fun firmarConGaudi() {
        conGaudi()
        Quien.borrar(targetContext)
        Copias(targetContext).descartar()
        abrir("archivo/factura.pdf")
        foto("1-leer")
        alla { p.firmar.empezar() }
        hasta("pregunta quién firma") { dicePanel(R.string.quien) }
        apretar(R.string.seguir)
        ver("sin los datos no sigue", dicePanel(R.string.falta_numero))
        val (numero, nombre) = enElPanel().filterIsInstance<EditText>()
        alla { for (c in "101230456") numero.append(c.toString()) }
        ver("le da forma a la cédula (${numero.text})", numero.text.toString() == "1-0123-0456")
        ver("y al corregirlo se va el aviso", !dicePanel(R.string.falta_numero))
        alla { nombre.setText("andrea munoz vega") }
        foto("2-quien")
        apretar(R.string.seguir)
        hasta("deja colocar la seña") { alla { p.hoja.sena?.dibujo != null } }
        foto("3-colocar")

        val antes = donde()
        ver("empieza dentro de la hoja", antes.left >= 0 && antes.right <= p.hoja.width && antes.bottom <= p.hoja.height)
        dedos(200, listOf(antes.centerX(), antes.centerY(), antes.centerX() - 120, antes.centerY() - 200))
        val movida = donde()
        // Android adelanta un poco el dedo, y al soltarlo lo deja ahí.
        ver("se arrastra ($antes → $movida)", abs(movida.top - antes.top + 200) < 10 && movida.left < antes.left)
        dedos(200, listOf(movida.right, movida.bottom, movida.right + 90, movida.bottom + 30))
        val grande = donde()
        ver("la esquina la agranda", grande.width() > movida.width() + 60 && abs(grande.left - movida.left) < 2)
        ver("sin deformarla", abs(grande.width() / grande.height() - Sena.ANCHO / Sena.ALTO) < 0.02)
        tocar(p.hoja.width * .3f, p.hoja.height * .5f)
        hasta("un toque la lleva ahí") { abs(donde().centerY() - p.hoja.height * .5f) < 3 }

        alla { (textos(p.pie).first().parent as View).let { (it.parent as View).performClick() } }
        hasta("muestra los diseños") { dicePanel(R.string.elegi_diseno) }
        SystemClock.sleep(1500)
        foto("4-disenos")
        alla { (enPanelSinTurno().first { it.text == "Dial" }.parent as View).performClick() }
        hasta("y se elige otro") { disenoGuardado(targetContext) == "dial" }
        foto("5-otro")

        apretar(R.string.firmar_con_gaudi)
        hasta("al volver, dice qué falta") { dicePanel(R.string.ya_firmaste) }
        foto("6-esperar")
        val original = context.assets.open("factura.pdf").use { it.readBytes() }
        val copia = recibida("recibida.pdf")
        ver("GAUDI recibió un PDF nuevo (${copia.size})", copia.size > 5000 && !copia.contentEquals(original) && copia[0] == '%'.code.toByte())
        val dice = String(recibida("recibida.txt"))
        ver("con su nombre, y sin poder tocarlo (${dice.replace('\n', ' ')})", dice == "factura.pdf\nsolo se lee")
        apretar(R.string.descartar_copia)
        ver("se puede descartar", Copias(targetContext).pendiente() == null && alla { !p.franja.isShown })
    }

    /** Dónde empieza el teclado, según Android y no según Pidi. Nulo si no está. */
    private fun arribaDelTeclado(): Int? {
        val donde = Rect()
        val t = uiAutomation.windows.find { it.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD } ?: return null
        t.getBoundsInScreen(donde)
        return donde.top.takeIf { donde.height() > 100 }
    }

    /** Lo que se escribe tiene que quedar a la vista, con el teclado abierto. */
    private fun teclado() {
        serviceInfo()
        Quien.borrar(targetContext)
        abrir("archivo/factura.pdf")
        alla { p.firmar.pedirQuien(null) }
        hasta("pregunta quién firma") { dicePanel(R.string.quien) }
        val campos = enElPanel().filterIsInstance<EditText>()
        for ((n, campo) in campos.withIndex()) {
            alla {
                campo.requestFocus()
                campo.context.getSystemService(InputMethodManager::class.java).showSoftInput(campo, 0)
            }
            hasta("sube el teclado ${n + 1}") { arribaDelTeclado() != null }
            SystemClock.sleep(900)
            val (arriba, abajo) = alla { IntArray(2).also(campo::getLocationOnScreen)[1].let { it to it + campo.height } }
            val teclado = arribaDelTeclado() ?: 0
            foto("teclado-${n + 1}")
            ver("el campo ${n + 1} queda a la vista ($arriba a $abajo, teclado en $teclado)", arriba > 0 && abajo <= teclado)
        }
    }

    private fun serviceInfo() {
        uiAutomation.serviceInfo = uiAutomation.serviceInfo.apply {
            flags = flags or AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS
        }
    }

    private fun enPanelSinTurno() = p.firmar.panel?.let { textos(it.lugar) }.orEmpty()

    /** Como si GAUDI la hubiera firmado: lo que se le dio y lo que devuelve son de `con_gaudi.rs`. */
    private fun devolver(cual: String) {
        conGaudi()
        val c = Copias(targetContext)
        val quien = Quien("andrea munoz vega", 0, "1-0123-0456")
        quien.guardar(targetContext)
        for (f in listOf("preparada", "original")) {
            targetContext.filesDir.resolve("gaudi/$f.pdf").outputStream().use { a ->
                context.assets.open(if (f == "preparada") "gaudi/enviada.pdf" else "factura.pdf").use { it.copyTo(a) }
            }
        }
        c.anotar(Pedido("Contrato.pdf", quien, 0, Sitio(0, 300f, 600f, 1f)))
        val i = Intent(Intent.ACTION_SEND).setType("application/pdf")
            .putExtra(Intent.EXTRA_STREAM, Uri.parse("content://com.centeran.pidi.muestras/archivo/gaudi/$cual.pdf"))
            .setClass(targetContext, Principal::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_MULTIPLE_TASK)
        p = startActivitySync(i) as Principal
        hasta("abre $cual") { estado().pagina == 1 && dibujada() }
    }

    private fun vuelve() {
        devolver("enviada")
        hasta("sin firmar, dice qué falta") { dicePanel(R.string.ya_firmaste) }
        ver("y la sigue esperando", Copias(targetContext).pendiente() != null)
        alla { p.finishAndRemoveTask() }

        devolver("vuelve")
        hasta("firmada, lo dice en verde") { alla { p.franja.isShown && p.franja.tono == Franja.Tono.BIEN } }
        ver("con el nombre del certificado (${alla { p.franja.titulo.text }})", alla { p.franja.titulo.text }.contains("ANDREA MUÑOZ VEGA"))
        ver("ya no espera nada", Copias(targetContext).pendiente() == null)
        ver("se puede guardar", alla { p.pie.isShown && p.tituloDelDocumento() == "Contrato-firmado.pdf" })
        foto("7-firmado")
        val (x, y) = enHoja(433f, 648f)
        tocar(x, y)
        hasta("tocar la seña cuenta de la firma") { dicePanel(R.string.vale) }
        foto("8-detalle")
        apretar(R.string.entendido)
        val sitio = targetContext.cacheDir.resolve("guardada.pdf")
        alla { p.firmar.guardarEn(Uri.fromFile(sitio)) }
        hasta("se guarda igual a como llegó") {
            sitio.exists() && sitio.readBytes().contentEquals(context.assets.open("gaudi/vuelve.pdf").use { it.readBytes() })
        }
        sitio.delete()
        alla { p.finishAndRemoveTask() }

        devolver("otro-nombre")
        hasta("con otro nombre, lo explica") { dicePanel(R.string.no_coinciden) }
        ver("y corrige el de la seña", Quien.guardado(targetContext)?.nombre == "ANDREA MUÑOZ SOLÍS")
        ver("arriba, en rojo", alla { p.franja.tono } == Franja.Tono.MAL && alla { !p.pie.isShown })
        foto("9-otro-nombre")
        apretar(R.string.firmar_de_nuevo)
        hasta("la prepara de nuevo y la entrega") { dicePanel(R.string.ya_firmaste) }
        ver("con el nombre corregido", Copias(targetContext).pendiente()?.quien?.nombre == "ANDREA MUÑOZ SOLÍS")
        alla { p.finishAndRemoveTask() }

        devolver("otra-persona")
        hasta("si firmó otro, no la guarda") { dicePanel(R.string.otra_persona) }
        apretar(R.string.descartar)
        abrir("archivo/gaudi/enviada.pdf")
        // Lo que se puede tocar se lee después de la primera página.
        hasta("una seña sin firma lo dice") {
            enHoja(433f, 648f).let { (x, y) -> tocar(x, y) }
            SystemClock.sleep(400)
            dicePanel(R.string.sena_sola)
        }
        foto("10-sin-firma")
    }

    /** Lo deja donde lo dejaría GAUDI, en una carpeta de verdad. */
    private fun enCarpeta(donde: String, nombre: String, cual: String) {
        val v = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, nombre)
            put(MediaStore.MediaColumns.MIME_TYPE, "application/pdf")
            put(MediaStore.MediaColumns.RELATIVE_PATH, "Documents/$donde")
        }
        val r = targetContext.contentResolver
        val u = r.insert(MediaStore.Files.getContentUri("external"), v)!!
        r.openOutputStream(u)!!.use { a -> context.assets.open(cual).use { it.copyTo(a) } }
        dejados += u
    }

    private val dejados = mutableListOf<Uri>()

    /** Toca un botón de otra aplicación: acá, los de Android para elegir una carpeta. */
    private fun tocarAfuera(dice: String) = hasta("Android muestra «$dice»") {
        val n = uiAutomation.windows.firstNotNullOfOrNull { v ->
            v.root?.findAccessibilityNodeInfosByText(dice)?.find { it.text?.toString().equals(dice, true) && it.isEnabled }
        }
        generateSequence(n) { it.parent }.find { it.isClickable }?.performAction(AccessibilityNodeInfo.ACTION_CLICK) == true
    }

    private fun permisos() = targetContext.contentResolver.persistedUriPermissions

    private fun soltarPermisos() = permisos().forEach {
        targetContext.contentResolver.releasePersistableUriPermission(it.uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }

    private fun carpeta() {
        serviceInfo()
        soltarPermisos()
        try {
            enCarpeta("Otra", "Ajeno.pdf", "informe.pdf")
            enCarpeta(Carpeta.NOMBRE, "Ajeno.pdf", "informe.pdf")
            devolver("enviada")
            hasta("ofrece la carpeta") { dicePanel(R.string.carpeta_permitir) }
            foto("11-carpeta")
            ver("si elige otra, no se queda con el permiso", !alla { p.firmar.permitir(otraCarpeta()); permisos().any() })
            apretar(R.string.carpeta_permitir)
            tocarAfuera("Use this folder")
            tocarAfuera("Allow")
            hasta("sin la copia, la sigue esperando") { dicePanel(R.string.termina) }
            foto("12-termina")
            ver("el permiso queda, y es solo para leer", permisos().single().let { it.isReadPermission && !it.isWritePermission })

            enCarpeta(Carpeta.NOMBRE, "Contrato.pdf", "gaudi/vuelve.pdf")
            // Va a GAUDI, que no contesta nada, y vuelve: es lo que pasa con «Finalizar».
            apretar(R.string.enviar_otra_vez)
            hasta("al volver, la abre sola") { alla { p.franja.isShown && p.franja.tono == Franja.Tono.BIEN } }
            ver("y es la firmada", alla { p.pie.isShown && p.tituloDelDocumento() == "Contrato-firmado.pdf" })
            ver("ya no espera nada", Copias(targetContext).pendiente() == null && !dicePanel(R.string.termina))
            alla { p.finishAndRemoveTask() }
            borrarDejados()

            devolver("enviada")
            hasta("otra vez, sin pedir la carpeta") { dicePanel(R.string.termina) }
            enCarpeta(Carpeta.NOMBRE, "Contrato.pdf", "gaudi/otra-persona.pdf")
            apretar(R.string.enviar_otra_vez)
            hasta("si firmó otro, lo dice") { dicePanel(R.string.otra_persona) }
            apretar(R.string.descartar)
        } finally {
            borrarDejados()
            soltarPermisos()
        }
    }

    private fun otraCarpeta() =
        DocumentsContract.buildTreeDocumentUri("com.android.externalstorage.documents", "primary:Documents/Otra")

    private fun borrarDejados() {
        for (u in dejados) targetContext.contentResolver.delete(u, null, null)
        dejados.clear()
    }

    private fun noSeFirma() {
        conGaudi()
        for ((cual, por) in listOf("firmas/valida" to R.string.fallo_firmado, "tamanos" to 0)) {
            abrir("archivo/$cual.pdf")
            alla { p.firmar.empezar() }
            if (por != 0) hasta("$cual: dice por qué no") { dicePanel(por) }
            else hasta("$cual: se puede") { alla { p.firmar.colocando } }
            alla { p.onBackPressed() }
        }
        Firmar.GAUDI = "no.esta"
        abrir("archivo/factura.pdf")
        alla { p.firmar.empezar() }
        hasta("sin GAUDI, dice dónde está") { dicePanel(R.string.sin_gaudi) }
    }

    /** El texto lo arma `licencias.py` al compilar: que esté, y que diga lo principal. */
    private fun licencias() {
        val t = targetContext.assets.open("LICENCIAS.txt").bufferedReader().use { it.readText() }
        ver("están todas (${t.length} letras)", listOf("Pidi", "PDFium", "esign-motor", "lopdf", "OFL").all { it in t })
        ver("sin marcas de página web", "</p>" !in t && "&#6" !in t)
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

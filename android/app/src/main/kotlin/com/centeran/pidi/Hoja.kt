package com.centeran.pidi

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.os.SystemClock
import android.view.GestureDetector
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.widget.OverScroller
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import kotlin.math.abs
import kotlin.math.pow
import kotlin.math.roundToInt

/** Donde se ven las páginas, y los gestos para moverse por ellas. */
class Hoja(contexto: Context, private val doc: Documento) : View(contexto) {
    /** Un pedazo de página ya dibujado, y dónde va en una hoja de ese ancho. */
    private class Lamina(val id: Int, val mapa: Bitmap, val ancho: Int, val lugar: Rect) {
        /** Con otro zoom es un adelanto, estirado hasta que llegue el dibujo nuevo. */
        fun en(hoja: Rect): Rect {
            val k = hoja.width().toFloat() / ancho
            fun a(v: Int) = if (k == 1f) v else (v * k).roundToInt()
            return Rect(
                hoja.left + a(lugar.left), hoja.top + a(lugar.top),
                hoja.left + a(lugar.right), hoja.top + a(lugar.bottom),
            )
        }
    }

    private class Resalte(val mapa: Bitmap, val x: Float, val y: Float)

    /** Una página en la pantalla. */
    private class Puesta(val pagina: Int, val lugar: Rect, val mala: Boolean, val resaltes: List<Resalte>)

    var alTocarEnlace: (String) -> Unit = {}
    var alElegir: () -> Unit = {}
    var alSoltar: () -> Unit = {}

    /** La seña que se está colocando, si se está firmando. Mientras tanto no hay enlaces ni se elige texto. */
    var sena: Sena? = null
        private set

    fun colocar(s: Sena?) {
        sena = s
        s?.empezar(hojas(), RectF(0f, 0f, width.toFloat(), height.toFloat()))
        invalidate()
    }

    internal fun dondeLaSena() = sena?.enPantalla(hojas())?.let(::RectF)

    private fun hojas() = puestas.map { Sena.Hoja(it.pagina, RectF(it.lugar)) }

    private val dp = resources.displayMetrics.density
    private val laminas = HashMap<Int, Lamina>()

    /** La última lámina que se mandó a traer de cada página. */
    private val pedidas = HashMap<Int, Int>()
    private var puestas = listOf<Puesta>()
    private var pagina = 0
    private var paginas = 0

    private val papel = Paint().apply { color = 0xFFFFFFFF.toInt() }
    private val dibujo = Paint(Paint.FILTER_BITMAP_FLAG)
    private val aviso = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = 0xFF5B606B.toInt()
        textSize = 14 * resources.displayMetrics.puntoDeLetra()
        textAlign = Paint.Align.CENTER
    }

    // --- Lo que dice el núcleo -------------------------------------------------------------------

    fun estado(e: Documento.Estado) {
        if (e.pagina != pagina || e.paginas != paginas) {
            pagina = e.pagina
            paginas = e.paginas
            invalidate()
        }
    }

    /** Trae lo que haya para pintar. Lo que no cambió no se vuelve a copiar. */
    fun sincronizar() {
        val v = doc.con(Nucleo::pintar)
        val nuevas = ArrayList<Puesta>()
        var i = 0
        var resalte = 0
        fun rect(desde: Int) = Rect(v[desde], v[desde + 1], v[desde] + v[desde + 2], v[desde + 1] + v[desde + 3])
        while (i < v.size) {
            val pagina = v[i]
            val lugar = rect(i + 1)
            val mala = v[i + 5] != 0
            val id = v[i + 6]
            if (id != 0 && pedidas.put(pagina, id) != id) {
                val suyo = rect(i + 7).apply { offset(-lugar.left, -lugar.top) }
                traer(pagina, id, v[i + 11], v[i + 12], lugar.width(), suyo)
            }
            val resaltes = ArrayList<Resalte>(v[i + 13])
            i += 14
            repeat(v[i - 1]) {
                val m = Bitmap.createBitmap(v[i + 2], v[i + 3], Bitmap.Config.ARGB_8888)
                val cual = resalte++
                if (doc.con { Nucleo.copiarResalte(it, cual, m) }) {
                    resaltes += Resalte(m, v[i].toFloat(), v[i + 1].toFloat())
                }
                i += 4
            }
            nuevas += Puesta(pagina, lugar, mala, resaltes)
        }
        puestas = nuevas
        val vistas = nuevas.mapTo(HashSet()) { it.pagina }
        laminas.keys.retainAll(vistas)
        pedidas.keys.retainAll(vistas)
        invalidate()
    }

    /** Copiar una lámina son varios megas: se hace en otro hilo, para que la página no se trabe. */
    private fun traer(pagina: Int, id: Int, ancho: Int, alto: Int, hoja: Int, lugar: Rect) {
        val lamina = doc.con { Nucleo.tomarLamina(it, pagina) }
        COPISTA.execute {
            val m = Bitmap.createBitmap(ancho, alto, Bitmap.Config.ARGB_8888)
            m.setHasAlpha(false)
            if (!Nucleo.copiarLamina(lamina, m)) return@execute
            m.prepareToDraw()
            post {
                // Mientras tanto pudo llegar otra más nueva.
                if (pedidas[pagina] == id) {
                    laminas[pagina] = Lamina(id, m, hoja, lugar)
                    invalidate()
                }
            }
        }
    }

    override fun onDraw(c: Canvas) {
        for (p in puestas) {
            c.drawRect(p.lugar, papel)
            laminas[p.pagina]?.let { c.drawBitmap(it.mapa, null, it.en(p.lugar), dibujo) }
            // El primero tapa a los que siguen.
            for (r in p.resaltes.asReversed()) c.drawBitmap(r.mapa, r.x, r.y, null)
            if (p.mala) {
                val y = p.lugar.exactCenterY().coerceIn(p.lugar.top + 40 * dp, p.lugar.bottom.toFloat())
                c.drawText(context.getString(R.string.pagina_mala), p.lugar.exactCenterX(), y, aviso)
            }
        }
        sena?.pintar(c, hojas())
        riel(c)
    }

    override fun onSizeChanged(w: Int, h: Int, antesW: Int, antesH: Int) {
        if (w > 0 && h > 0) doc.con { Nucleo.medir(it, w, h, ppp(resources)) }
    }

    /** Si lo que se ve ya está dibujado con el zoom que tiene. */
    internal fun todoDibujado() = puestas.isNotEmpty() && puestas.all {
        val fuera = it.lugar.bottom <= 0 || it.lugar.top >= height
        fuera || it.mala || laminas[it.pagina]?.ancho == it.lugar.width()
    }

    /** Dónde está lo resaltado. */
    fun resaltado(): Rect? {
        val todo = Rect()
        for (r in puestas.flatMap { it.resaltes }) {
            todo.union(r.x.toInt(), r.y.toInt(), r.x.toInt() + r.mapa.width, r.y.toInt() + r.mapa.height)
        }
        return todo.takeIf { !it.isEmpty && it.intersect(0, 0, width, height) }
    }

    // --- El riel de la derecha: para ir lejos en un documento largo ------------------------------

    private val redondo = Paint(Paint.ANTI_ALIAS_FLAG)
    private val numero = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = 13 * resources.displayMetrics.puntoDeLetra()
        textAlign = Paint.Align.CENTER
    }
    private val caja = RectF()
    private var movido = 0L
    private var enElRiel = false

    private val altoDelMango = 52 * dp

    private fun arribaDelMango() =
        if (paginas < 2) 0f else (height - altoDelMango) * (pagina - 1) / (paginas - 1)

    /** Se ve al moverse, y un rato más. */
    private fun opacidad(): Float {
        if (paginas < PAGINAS_CON_RIEL) return 0f
        if (enElRiel) return 1f
        val quieto = SystemClock.uptimeMillis() - movido
        return (1f - (quieto - A_LA_VISTA) / DESPEDIDA).coerceIn(0f, 1f).takeIf { movido > 0 } ?: 0f
    }

    private fun seMovio() {
        movido = SystemClock.uptimeMillis()
        invalidate()
    }

    private fun riel(c: Canvas) {
        val cuanto = opacidad()
        if (cuanto == 0f) {
            systemGestureExclusionRects = emptyList()
            return
        }
        val arriba = arribaDelMango()
        val alfa = (cuanto * 255).roundToInt()
        caja.set(width - 10 * dp, arriba + 4 * dp, width - 4 * dp, arriba + altoDelMango - 4 * dp)
        redondo.color = context.getColor(if (enElRiel) R.color.chispa else R.color.detalle)
        redondo.alpha = alfa
        c.drawRoundRect(caja, 3 * dp, 3 * dp, redondo)
        val texto = "$pagina / $paginas"
        val ancho = numero.measureText(texto) + 24 * dp
        val medio = arriba + altoDelMango / 2
        caja.set(width - 20 * dp - ancho, medio - 15 * dp, width - 20 * dp, medio + 15 * dp)
        redondo.color = context.getColor(R.color.barra)
        redondo.alpha = alfa
        c.drawRoundRect(caja, 15 * dp, 15 * dp, redondo)
        numero.color = context.getColor(R.color.texto)
        numero.alpha = alfa
        c.drawText(texto, caja.centerX(), caja.centerY() - (numero.ascent() + numero.descent()) / 2, numero)
        // Ahí, deslizar desde el borde no es «volver».
        val y = arriba.roundToInt()
        systemGestureExclusionRects =
            listOf(Rect(width - (40 * dp).roundToInt(), y, width, y + altoDelMango.roundToInt()))
        if (!enElRiel) postInvalidateDelayed(if (cuanto == 1f) 100 else 16)
    }

    private fun tomaElRiel(e: MotionEvent): Boolean {
        val arriba = arribaDelMango()
        return opacidad() > 0.2f && e.x > width - 40 * dp && e.y in arriba - 8 * dp..arriba + altoDelMango + 8 * dp
    }

    private fun seguirElRiel(y: Float) {
        val parte = ((y - altoDelMango / 2) / (height - altoDelMango)).coerceIn(0f, 1f)
        val a = 1 + (parte * (paginas - 1)).roundToInt()
        if (a != pagina) doc.con { Nucleo.saltar(it, a) }
        seMovio()
    }

    // --- Los dedos -------------------------------------------------------------------------------

    private val envion = OverScroller(contexto)
    private var envionX = 0
    private var envionY = 0
    private var restoX = 0f
    private var restoY = 0f
    private var eligiendo = false
    private var pellizco = false
    private var acercando: ValueAnimator? = null

    private fun mover(dx: Float, dy: Float): Boolean {
        val (x, y) = (dx + restoX) to (dy + restoY)
        val (ex, ey) = x.roundToInt() to y.roundToInt()
        restoX = x - ex
        restoY = y - ey
        if (ex == 0 && ey == 0) return true
        seMovio()
        return doc.con { Nucleo.mover(it, ex, ey) }
    }

    private fun frenar() {
        envion.forceFinished(true)
        acercando?.cancel()
        doc.con(Nucleo::frenar)
    }

    private val lupa = ScaleGestureDetector(contexto, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScaleBegin(d: ScaleGestureDetector): Boolean {
            pellizco = true
            return paginas > 0
        }

        override fun onScale(d: ScaleGestureDetector): Boolean {
            doc.con { Nucleo.acercar(it, d.scaleFactor, d.focusX, d.focusY) }
            return true
        }
    }).apply { isQuickScaleEnabled = false }

    private val gestos = GestureDetector(contexto, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(e: MotionEvent) = true

        override fun onScroll(e1: MotionEvent?, e2: MotionEvent, dx: Float, dy: Float): Boolean {
            mover(-dx, -dy)
            return true
        }

        override fun onFling(e1: MotionEvent?, e2: MotionEvent, vx: Float, vy: Float): Boolean {
            if (pellizco) return false
            envionX = 0
            envionY = 0
            // Casi vertical es vertical: con zoom, la página no se va para el costado.
            val x = if (abs(vx) * 2 < abs(vy)) 0f else vx
            envion.fling(0, 0, x.roundToInt(), vy.roundToInt(), -LEJOS, LEJOS, -LEJOS, LEJOS)
            postInvalidateOnAnimation()
            return true
        }

        override fun onSingleTapConfirmed(e: MotionEvent): Boolean {
            sena?.let {
                it.centrar(hojas(), e.x, e.y)
                invalidate()
                return true
            }
            val habia = doc.con(Nucleo::haySeleccion)
            val enlace = doc.con { Nucleo.tocar(it, e.x.toInt(), e.y.toInt()) }
            if (habia) alSoltar()
            if (!enlace.isNullOrEmpty()) alTocarEnlace(enlace)
            if (enlace == null) performClick()
            return true
        }

        override fun onDoubleTap(e: MotionEvent): Boolean {
            val ahora = doc.con { Nucleo.aLoAncho(it, e.y) }
            acercarDeAPoco(if (ahora > 1.05f) 1 / ahora else 2.5f / ahora, e.x, e.y)
            return true
        }

        override fun onLongPress(e: MotionEvent) {
            if (pellizco || sena != null) return
            eligiendo = doc.con { Nucleo.elegirPalabra(it, e.x.toInt(), e.y.toInt()) }
            if (eligiendo) performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        }
    })

    private fun acercarDeAPoco(factor: Float, x: Float, y: Float) {
        var hecho = 1f
        acercando = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 220
            addUpdateListener {
                val toca = factor.pow(it.animatedValue as Float)
                doc.con { m -> Nucleo.acercar(m, toca / hecho, x, y) }
                hecho = toca
            }
            start()
        }
    }

    override fun computeScroll() {
        if (!envion.computeScrollOffset()) return
        val (dx, dy) = envion.currX - envionX to envion.currY - envionY
        envionX = envion.currX
        envionY = envion.currY
        // Se llegó al borde: no hay más nada que recorrer.
        if (!mover(dx.toFloat(), dy.toFloat())) envion.forceFinished(true) else postInvalidateOnAnimation()
    }

    private var dedo = 0 to 0
    private var conLaSena = false

    /** Con la seña cerca del borde, la página corre sola: así se llega a otra sin soltarla. */
    private val correr = object : Runnable {
        override fun run() {
            val s = sena ?: return
            if (!conLaSena) return
            val (x, y) = dedo.first.toFloat() to dedo.second.toFloat()
            val borde = 56 * dp
            val cuanto = when {
                y < borde -> borde - y
                y > height - borde -> height - borde - y
                else -> 0f
            }.coerceIn(-borde, borde) / borde * 9 * dp
            if (cuanto != 0f && mover(0f, cuanto)) {
                s.seguir(hojas(), x, y)
                invalidate()
            }
            postOnAnimation(this)
        }
    }

    private fun llevarLaSena(e: MotionEvent, s: Sena, termina: Boolean): Boolean {
        dedo = e.x.toInt() to e.y.toInt()
        if (e.actionMasked != MotionEvent.ACTION_DOWN) s.seguir(hojas(), e.x, e.y)
        conLaSena = !termina
        removeCallbacks(correr)
        if (!termina) postOnAnimation(correr)
        invalidate()
        return true
    }

    /** Con el dedo fuera de la página, lo elegido sigue creciendo solo. */
    private val perseguir = object : Runnable {
        override fun run() {
            if (eligiendo && doc.con { Nucleo.perseguir(it, dedo.first, dedo.second) }) postOnAnimation(this)
        }
    }

    @SuppressLint("ClickableViewAccessibility") // El toque llega a `performClick` desde los gestos.
    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_DOWN) {
            pellizco = false
            frenar()
            conLaSena = sena?.agarrar(hojas(), e.x, e.y) == true
            enElRiel = !conLaSena && tomaElRiel(e)
        }
        val termina = e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_CANCEL
        sena?.takeIf { conLaSena }?.let { return llevarLaSena(e, it, termina) }
        if (enElRiel) {
            if (termina) enElRiel = false else seguirElRiel(e.y)
            seMovio()
            return true
        }
        if (eligiendo) {
            if (termina) {
                eligiendo = false
                alElegir()
            } else {
                dedo = e.x.toInt() to e.y.toInt()
                removeCallbacks(perseguir)
                perseguir.run()
            }
            if (!termina) return true
        }
        lupa.onTouchEvent(e)
        gestos.onTouchEvent(e)
        return true
    }

    // --- Un teclado ------------------------------------------------------------------------------

    private val deslizar = object : Runnable {
        override fun run() {
            seMovio()
            if (doc.con(Nucleo::avanzar)) postOnAnimation(this)
        }
    }

    override fun onKeyDown(tecla: Int, e: KeyEvent): Boolean {
        val abajo = when (tecla) {
            KeyEvent.KEYCODE_PAGE_DOWN, KeyEvent.KEYCODE_DPAD_DOWN -> true
            KeyEvent.KEYCODE_PAGE_UP, KeyEvent.KEYCODE_DPAD_UP -> false
            KeyEvent.KEYCODE_SPACE -> !e.isShiftPressed
            else -> return super.onKeyDown(tecla, e)
        }
        doc.con { Nucleo.pantalla(it, abajo) }
        removeCallbacks(deslizar)
        deslizar.run()
        return true
    }

    init {
        isFocusable = true
        isFocusableInTouchMode = true
        defaultFocusHighlightEnabled = false
    }

    private companion object {
        val COPISTA: ExecutorService = Executors.newSingleThreadExecutor()
        const val PAGINAS_CON_RIEL = 4
        const val A_LA_VISTA = 1200f
        const val DESPEDIDA = 300f
        const val LEJOS = 1_000_000
    }
}

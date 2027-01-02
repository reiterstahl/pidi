package com.centeran.pidi

import android.content.res.Resources
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/** La seña mientras se elige dónde va. Vive en puntos de su página: si la página se mueve o se acerca, va con ella. */
class Sena(r: Resources, private val medidas: FloatArray) {
    /** Una página en la pantalla: cuál, y su lugar. */
    class Hoja(val pagina: Int, val lugar: RectF)

    var dibujo: Bitmap? = null
    var sitio = Sitio(0, 0f, 0f, 1f)
        private set

    private val dp = r.displayMetrics.density
    private val lugar = RectF()
    private val pinta = Paint(Paint.FILTER_BITMAP_FLAG)
    private val linea = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2 * dp
        color = CHISPA
    }
    private val punto = Paint(Paint.ANTI_ALIAS_FLAG)

    private fun ancho(pagina: Int) = medidas.getOrElse(2 * pagina) { 612f }
    private fun alto(pagina: Int) = medidas.getOrElse(2 * pagina + 1) { 792f }

    /** Adentro de la hoja y de un tamaño que se lea: lo mismo que hace el que la estampa. */
    private fun dentro(s: Sitio): Sitio {
        val (w, h) = ancho(s.pagina) to alto(s.pagina)
        val escala = min(s.escala.coerceIn(CHICA, GRANDE), min(w / ANCHO, h / ALTO))
        val x = min(s.x, w - ANCHO * escala).coerceAtLeast(0f)
        val y = min(s.y, h - ALTO * escala).coerceAtLeast(0f)
        return Sitio(s.pagina, x, y, escala)
    }

    fun poner(s: Sitio) {
        sitio = dentro(s)
    }

    private fun escalaDe(h: Hoja) = h.lugar.width() / ancho(h.pagina)

    /** Abajo a la derecha de lo que se ve. */
    fun empezar(hojas: List<Hoja>, vista: RectF) {
        val h = hojas.maxByOrNull { min(it.lugar.bottom, vista.bottom) - max(it.lugar.top, vista.top) } ?: return
        val k = escalaDe(h)
        val derecha = (min(h.lugar.right, vista.right) - h.lugar.left) / k
        val abajo = (min(h.lugar.bottom, vista.bottom) - h.lugar.top) / k
        poner(Sitio(h.pagina, derecha - ANCHO - AIRE, abajo - ALTO - AIRE, 1f))
    }

    /** Dónde está en la pantalla. `null` si su página no se ve. */
    fun enPantalla(hojas: List<Hoja>): RectF? {
        val h = hojas.find { it.pagina == sitio.pagina } ?: return null
        val k = escalaDe(h)
        val (x, y) = h.lugar.left + sitio.x * k to h.lugar.top + sitio.y * k
        lugar.set(x, y, x + ANCHO * sitio.escala * k, y + ALTO * sitio.escala * k)
        return lugar
    }

    /** Deja su centro lo más cerca que se pueda de ese punto de la pantalla, en la página que esté ahí. */
    fun centrar(hojas: List<Hoja>, x: Float, y: Float) {
        val h = hojas.minByOrNull { max(it.lugar.top - y, y - it.lugar.bottom) } ?: return
        val k = escalaDe(h)
        val (cx, cy) = (x - h.lugar.left) / k to (y - h.lugar.top) / k
        val s = sitio.escala
        poner(Sitio(h.pagina, cx - ANCHO * s / 2, cy - ALTO * s / 2, s))
    }

    fun pintar(c: Canvas, hojas: List<Hoja>) {
        val r = enPantalla(hojas) ?: return
        dibujo?.let { c.drawBitmap(it, null, r, pinta) }
        c.drawRect(r, linea)
        punto.color = 0xFFFFFFFF.toInt()
        c.drawCircle(r.right, r.bottom, 11 * dp, punto)
        punto.color = CHISPA
        c.drawCircle(r.right, r.bottom, 9 * dp, punto)
    }

    // --- El dedo ---------------------------------------------------------------------------------

    private var estira = false
    private var restoX = 0f
    private var restoY = 0f

    /** Si el dedo la agarró: de la esquina, para cambiarle el tamaño, o de cualquier otra parte. */
    fun agarrar(hojas: List<Hoja>, x: Float, y: Float): Boolean {
        val r = enPantalla(hojas) ?: return false
        estira = hypot(x - r.right, y - r.bottom) < 28 * dp
        restoX = x - if (estira) r.right else r.centerX()
        restoY = y - if (estira) r.bottom else r.centerY()
        val m = 6 * dp
        return estira || (x in r.left - m..r.right + m && y in r.top - m..r.bottom + m)
    }

    fun seguir(hojas: List<Hoja>, x: Float, y: Float) {
        if (!estira) return centrar(hojas, x - restoX, y - restoY)
        val h = hojas.find { it.pagina == sitio.pagina } ?: return
        val k = escalaDe(h)
        // El dedo va por la diagonal: vale lo que pida el lado que más se alejó.
        val porAncho = ((x - restoX - h.lugar.left) / k - sitio.x) / ANCHO
        val porAlto = ((y - restoY - h.lugar.top) / k - sitio.y) / ALTO
        val cabe = min((ancho(sitio.pagina) - sitio.x) / ANCHO, (alto(sitio.pagina) - sitio.y) / ALTO)
        poner(sitio.copy(escala = min(max(porAncho, porAlto), cabe)))
    }

    companion object {
        /** Lo que mide la seña, en puntos, sin agrandarla. Todos los diseños miden lo mismo. */
        const val ANCHO = 266f
        const val ALTO = 96f
        private const val CHICA = 0.6f
        private const val GRANDE = 2f
        private const val AIRE = 36f
        private const val CHISPA = 0xFFFF4F2E.toInt()
    }
}

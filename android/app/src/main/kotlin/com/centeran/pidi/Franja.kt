package com.centeran.pidi

import android.content.Context
import android.view.Gravity
import android.view.View
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

/** Un renglón o dos encima de la página: lo que se sabe de las firmas, o qué hay que hacer. */
class Franja(contexto: Context) : LinearLayout(contexto) {
    enum class Tono(val fondo: Int, val titulo: Int, val detalle: Int, val icono: Int) {
        /** Ni verde ni roja: no se sabe. */
        NEUTRA(R.color.franja, R.color.texto, R.color.detalle, 0),
        DUDA(R.color.franja, R.color.texto, R.color.detalle, R.drawable.ojo),
        GUIA(R.color.guia, R.color.texto, R.color.texto, 0),
        BIEN(R.color.bien, R.color.bien_texto, R.color.bien_detalle, R.drawable.bien),
        MAL(R.color.mal, R.color.mal_texto, R.color.mal_detalle, R.drawable.mal),
    }

    private val icono = ImageView(contexto)
    internal val titulo = texto(contexto, "", 16f, R.color.texto, true)
    private val detalle = texto(contexto, "", 13f, R.color.detalle)
    private val mas = ImageView(contexto).apply { setImageResource(R.drawable.ver) }
    private val cancelar: TextView = texto(contexto, contexto.getString(R.string.cancelar), 15f, R.color.texto, true).apply {
        gravity = Gravity.CENTER
        minHeight = resources.dp(48)
        setPadding(resources.dp(12), 0, resources.dp(4), 0)
    }
    internal var tono = Tono.NEUTRA
        private set

    init {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = resources.dp(56)
        visibility = GONE
        val lado = resources.dp(26)
        addView(icono, LayoutParams(lado, lado).apply { marginEnd = resources.dp(12) })
        addView(LinearLayout(contexto).apply {
            orientation = VERTICAL
            addView(titulo)
            addView(detalle)
        }, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        addView(mas, resources.dp(22), resources.dp(22))
        addView(cancelar)
    }

    /** `alTocar` la vuelve un botón; `alCancelar` le agrega uno. */
    fun mostrar(t: Tono, dice: String, explica: String, alTocar: (() -> Unit)? = null, alCancelar: (() -> Unit)? = null) {
        tono = t
        background = if (alTocar == null) redondeado(context, t.fondo, 0) else tocable(context, t.fondo, 0)
        titulo.text = dice
        titulo.setTextColor(context.getColor(t.titulo))
        detalle.text = explica
        detalle.setTextColor(context.getColor(t.detalle))
        icono.setImageResource(t.icono)
        icono.visibility = if (t.icono == 0) GONE else VISIBLE
        mas.visibility = if (alTocar == null) GONE else VISIBLE
        mas.imageTintList = context.getColorStateList(t.titulo)
        cancelar.visibility = if (alCancelar == null) GONE else VISIBLE
        cancelar.setOnClickListener { alCancelar?.invoke() }
        setOnClickListener(alTocar?.let { f -> OnClickListener { f() } })
        isClickable = alTocar != null
        visibility = VISIBLE
    }

    fun esconder() {
        visibility = View.GONE
    }

    /** Lo que ocupan los bordes del teléfono. Arriba, solo si no está la barra. */
    fun bordes(izquierda: Int, arriba: Int, derecha: Int) {
        val (x, y) = resources.dp(16) to resources.dp(8)
        setPadding(izquierda + x, arriba + y, derecha + x, y)
    }
}

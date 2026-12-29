package com.centeran.pidi

import android.content.Context
import android.util.TypedValue
import android.widget.LinearLayout
import android.widget.TextView

/**
 * Avisa que el documento trae una firma que Pidi todavía no comprueba. No es verde ni roja: sería decir algo que no se
 * sabe.
 */
class Franja(contexto: Context) : LinearLayout(contexto) {
    init {
        orientation = VERTICAL
        visibility = GONE
        setBackgroundColor(contexto.getColor(R.color.franja))
        addView(renglon(R.string.firmado, 15f, R.color.texto))
        addView(renglon(R.string.sin_comprobar, 13f, R.color.detalle))
    }

    private fun renglon(dice: Int, sp: Float, color: Int) = TextView(context).apply {
        setText(dice)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
        setTextColor(context.getColor(color))
    }

    /** Lo que ocupan los bordes del teléfono a cada lado. */
    fun bordes(izquierda: Int, derecha: Int) {
        val (x, y) = resources.dp(16) to resources.dp(8)
        setPadding(izquierda + x, y, derecha + x, y)
    }
}

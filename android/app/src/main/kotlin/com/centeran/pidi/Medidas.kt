package com.centeran.pidi

import android.content.res.Resources
import android.util.DisplayMetrics
import android.util.TypedValue
import kotlin.math.roundToInt

/** Cien por ciento, para el núcleo, son 96 puntos por pulgada. En Android esa medida es de 160. */
fun ppp(r: Resources) = (r.displayMetrics.density * 96).roundToInt()

/** Cuántos píxeles mide un punto de letra, con el tamaño que la persona eligió para todo el teléfono. */
fun DisplayMetrics.puntoDeLetra() = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 1f, this)

fun Resources.dp(v: Int) = (v * displayMetrics.density).roundToInt()

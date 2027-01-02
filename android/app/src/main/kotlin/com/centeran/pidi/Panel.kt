package com.centeran.pidi

import android.app.Dialog
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.os.Build
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import kotlin.math.min

fun texto(c: Context, dice: CharSequence, sp: Float, color: Int, fuerte: Boolean = false) = TextView(c).apply {
    text = dice
    setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
    setTextColor(c.getColor(color))
    if (fuerte) typeface = android.graphics.Typeface.create("sans-serif-medium", android.graphics.Typeface.NORMAL)
}

fun redondeado(c: Context, color: Int, radio: Int) = GradientDrawable().apply {
    setColor(c.getColor(color))
    cornerRadius = c.resources.dp(radio).toFloat()
}

/** Un fondo que responde al dedo. */
fun tocable(c: Context, color: Int, radio: Int) =
    RippleDrawable(ColorStateList.valueOf(0x2216181D), redondeado(c, color, radio), redondeado(c, R.color.panel, radio))

fun boton(c: Context, dice: Int, principal: Boolean, hace: () -> Unit) = Button(c).apply {
    setText(dice)
    isAllCaps = false
    stateListAnimator = null
    background = tocable(c, if (principal) R.color.chispa else R.color.boton, 12)
    setTextColor(c.getColor(if (principal) R.color.sobre_chispa else R.color.texto))
    setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
    minimumHeight = c.resources.dp(52)
    setOnClickListener { hace() }
}

/** Lo que sube desde abajo: un título, lo que haya que decir y los botones. */
class Panel(contexto: Context) : Dialog(contexto, R.style.Panel) {
    val lugar = LinearLayout(contexto).apply { orientation = LinearLayout.VERTICAL }

    init {
        val r = contexto.resources
        val radio = r.dp(22).toFloat()
        // El marco se achica con el teclado, y así lo de adentro se corre solo hasta donde se escribe.
        val marco = FrameLayout(contexto).apply {
            background = GradientDrawable().apply {
                setColor(contexto.getColor(R.color.panel))
                cornerRadii = floatArrayOf(radio, radio, radio, radio, 0f, 0f, 0f, 0f)
            }
            clipToOutline = true
            addView(ScrollView(contexto).apply { addView(lugar) }, MATCH_PARENT, WRAP_CONTENT)
        }
        setContentView(marco)
        lugar.setPadding(r.dp(20), r.dp(22), r.dp(20), r.dp(20))
        window!!.apply {
            setLayout(min(r.displayMetrics.widthPixels, r.dp(560)), WRAP_CONTENT)
            setGravity(Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL)
            setBackgroundDrawable(null)
            setWindowAnimations(android.R.style.Animation_InputMethod)
            addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
            setDimAmount(0.48f)
            @Suppress("DEPRECATION")
            setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
            if (Build.VERSION.SDK_INT >= 30) {
                // Llega hasta el borde de abajo, y lo de adentro queda por encima del teclado y de los botones del
                // teléfono. Sin esta marca, a un panel Android le dice siempre que no ocupan nada.
                addFlags(WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN)
                attributes = attributes.apply { fitInsetsTypes = 0 }
                setDecorFitsSystemWindows(false)
                marco.setOnApplyWindowInsetsListener { _, b ->
                    val s = b.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
                    marco.setPadding(0, s.top, 0, s.bottom)
                    WindowInsets.CONSUMED
                }
            }
        }
    }

    fun poner(v: View, arriba: Int = 0): Panel {
        lugar.addView(v, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
            topMargin = if (lugar.childCount == 0) 0 else context.resources.dp(arriba)
        })
        return this
    }

    fun titulo(dice: Int, icono: Int = 0): Panel {
        val t = texto(context, context.getString(dice), 21f, R.color.texto, true)
        t.isAccessibilityHeading = true
        if (icono == 0) return poner(t)
        return poner(LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            val lado = resources.dp(32)
            addView(ImageView(context).apply { setImageResource(icono) }, lado, lado)
            addView(t.apply { setPadding(resources.dp(12), 0, 0, 0) })
        })
    }

    fun decir(que: CharSequence, arriba: Int = 10, sp: Float = 15f) = poner(texto(context, que, sp, R.color.detalle), arriba)

    fun decir(que: Int, arriba: Int = 10, sp: Float = 15f) = decir(context.getString(que), arriba, sp)

    /** Un dato: qué es, en chico, y lo que dice. */
    fun dato(que: Int, dice: CharSequence) = poner(LinearLayout(context).apply {
        orientation = LinearLayout.VERTICAL
        addView(texto(context, context.getString(que), 13f, R.color.detalle))
        addView(texto(context, dice, 16f, R.color.texto).apply { setTextIsSelectable(true) })
    }, 12)

    /** Un botón que además cierra. */
    fun boton(dice: Int, principal: Boolean, arriba: Int = 10, hace: () -> Unit = {}) =
        poner(boton(context, dice, principal) {
            dismiss()
            hace()
        }, arriba)
}

package com.centeran.pidi

import android.animation.ValueAnimator
import android.content.Context
import android.content.res.Configuration
import android.graphics.Bitmap
import android.os.SystemClock
import android.text.InputType
import android.util.TypedValue
import android.view.Gravity
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import kotlin.math.ceil
import kotlin.math.min

/** Lo que ocupa el lugar de la página cuando no hay ninguna: la bienvenida, la contraseña o un problema. */
class Cartel(contexto: Context, private val doc: Documento) : ScrollView(contexto) {
    var alAbrir: () -> Unit = {}

    private val logo = ImageView(contexto).apply { contentDescription = context.getString(R.string.app) }
    private val titulo = texto(20f, R.color.texto)
    private val detalle = texto(15f, R.color.detalle)
    private val clave = EditText(contexto).apply {
        hint = context.getString(R.string.contrasena)
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
        imeOptions = EditorInfo.IME_ACTION_GO or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
        importantForAutofill = IMPORTANT_FOR_AUTOFILL_NO
        setOnEditorActionListener { _, _, _ ->
            seguir()
            true
        }
    }
    private val boton = Button(contexto).apply {
        backgroundTintList = context.getColorStateList(R.color.texto)
        setTextColor(context.getColor(R.color.fondo))
        setPadding(resources.dp(24), 0, resources.dp(24), 0)
        setOnClickListener { seguir() }
    }
    private var pide = false
    private var desde = 0L

    init {
        isFillViewport = true
        setBackgroundColor(contexto.getColor(R.color.fondo))
        val aire = resources.dp(24)
        addView(LinearLayout(contexto).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setPadding(aire, aire, aire, aire)
            val ancho = min(resources.displayMetrics.widthPixels - 2 * aire, resources.dp(420))
            for ((v, arriba) in listOf(logo to 0, titulo to 0, detalle to 8, clave to 16, boton to 20)) {
                val largo = if (v === boton || v === logo) LinearLayout.LayoutParams.WRAP_CONTENT else ancho
                addView(v, LinearLayout.LayoutParams(largo, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                    topMargin = resources.dp(arriba)
                })
            }
        })
        visibility = GONE
    }

    private fun texto(sp: Float, color: Int) = TextView(context).apply {
        gravity = Gravity.CENTER
        setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
        setTextColor(context.getColor(color))
    }

    private fun seguir() {
        if (!pide) return alAbrir()
        val c = clave.text.toString()
        if (c.isEmpty()) return
        clave.text.clear()
        doc.con { Nucleo.entrar(it, c) }
    }

    /** Lo que dice el núcleo, si dice algo. */
    fun sincronizar() {
        val partes = doc.texto(Documento.AVISO).split('\n', limit = 3)
        when (partes[0]) {
            "" -> visibility = GONE
            "bienvenida" -> {
                mostrar("", "", false)
                saludar()
            }
            "clave", "mala" -> {
                val mala = if (partes[0] == "mala") context.getString(R.string.clave_mala) else ""
                mostrar(context.getString(R.string.clave), mala, true)
                clave.requestFocus()
            }
            else -> mostrar(partes.getOrElse(1) { "" }, partes.getOrElse(2) { "" }, false)
        }
    }

    fun mostrar(dice: String, explica: String, pideClave: Boolean) {
        pide = pideClave
        titulo.text = dice
        detalle.text = explica
        for (v in listOf(titulo, detalle)) v.visibility = if (v.text.isEmpty()) GONE else VISIBLE
        logo.visibility = if (dice.isEmpty()) VISIBLE else GONE
        clave.visibility = if (pideClave) VISIBLE else GONE
        boton.setText(if (pideClave) R.string.entrar else R.string.abrir)
        visibility = VISIBLE
    }

    private fun saludar() {
        if (desde != 0L) return
        desde = SystemClock.uptimeMillis()
        cuadro()
    }

    /** Un cuadro del logo. Con las animaciones apagadas en el teléfono, aparece ya quieto. */
    private fun cuadro() {
        val escala = resources.displayMetrics.density * 0.72f
        val ancho = ceil(378.0 * escala.toDouble()).toInt()
        val alto = ceil(164.0 * escala.toDouble()).toInt()
        val noche = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        val va = if (ValueAnimator.areAnimatorsEnabled()) (SystemClock.uptimeMillis() - desde) / 1000f else 60f
        val m = Bitmap.createBitmap(ancho, alto, Bitmap.Config.ARGB_8888)
        val oscuro = noche == Configuration.UI_MODE_NIGHT_YES
        val sigue = Nucleo.logo(m, escala, va, oscuro, context.getColor(R.color.fondo))
        logo.setImageBitmap(m)
        if (sigue && isAttachedToWindow || va < 0.05f) postOnAnimation(::cuadro)
    }
}

package com.centeran.pidi

import android.content.Context
import android.text.Editable
import android.text.InputType
import android.text.TextUtils
import android.text.TextWatcher
import android.util.TypedValue
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.PopupMenu
import android.widget.TextView

/** Arriba: el nombre y la página, o el campo de buscar. */
class Barra(contexto: Context, private val doc: Documento) : LinearLayout(contexto) {
    var alPedirMenu: (PopupMenu) -> Unit = {}
    var alCambiarBusqueda: (Boolean) -> Unit = {}
    var alFirmar: () -> Unit = {}

    val buscando: Boolean get() = campo.visibility == VISIBLE

    private var sePuedeFirmar = false
    private val nombre = texto(17f, R.color.texto).apply { ellipsize = TextUtils.TruncateAt.MIDDLE }
    private val pagina = texto(13f, R.color.detalle)
    private val titulos = LinearLayout(contexto).apply {
        orientation = VERTICAL
        setPadding(resources.dp(16), 0, resources.dp(8), 0)
        addView(nombre)
        addView(pagina)
    }
    private val campo: EditText = EditText(contexto).apply {
        hint = context.getString(R.string.buscar)
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        imeOptions = EditorInfo.IME_ACTION_SEARCH or EditorInfo.IME_FLAG_NO_EXTRACT_UI
        background = null
        visibility = GONE
        setSingleLine()
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
        addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
            override fun onTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
            override fun afterTextChanged(s: Editable) {
                if (buscando) doc.con { Nucleo.buscar(it, s.toString()) }
            }
        })
        setOnEditorActionListener { _, _, e ->
            // Con un teclado de verdad avisa dos veces: al apretar y al soltar.
            if (e == null || e.action == KeyEvent.ACTION_DOWN) otro(true)
            teclado(false)
            true
        }
    }
    private val cuenta = texto(13f, R.color.detalle).apply {
        visibility = GONE
        accessibilityLiveRegion = ACCESSIBILITY_LIVE_REGION_POLITE
    }
    private val volver = boton(R.drawable.volver, R.string.volver) { dejarDeBuscar() }
    private val anterior = boton(R.drawable.arriba, R.string.anterior) { otro(false) }
    private val siguiente = boton(R.drawable.abajo, R.string.siguiente) { otro(true) }
    private val buscar = boton(R.drawable.buscar, R.string.buscar) { buscar() }
    private val firmar = boton(R.drawable.firmar, R.string.firmar) { alFirmar() }
    private val mas: ImageButton = boton(R.drawable.mas, R.string.mas) {
        PopupMenu(context, it, Gravity.END).also(alPedirMenu).show()
    }

    init {
        gravity = Gravity.CENTER_VERTICAL
        setBackgroundColor(contexto.getColor(R.color.barra))
        elevation = resources.dp(2).toFloat()
        minimumHeight = resources.dp(ALTO)
        val lado = resources.dp(48)
        addView(volver, lado, lado)
        addView(titulos, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        addView(campo, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        addView(cuenta)
        for (b in listOf(anterior, siguiente, buscar, firmar, mas)) addView(b, lado, lado)
        listOf(volver, anterior, siguiente).forEach { it.visibility = GONE }
        mostrar(null, doc.estado())
    }

    private fun texto(sp: Float, color: Int) = TextView(context).apply {
        setSingleLine()
        setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
        setTextColor(context.getColor(color))
    }

    private fun boton(dibujo: Int, dice: Int, hace: (View) -> Unit) = ImageButton(context).apply {
        setImageResource(dibujo)
        contentDescription = context.getString(dice)
        tooltipText = contentDescription
        val v = TypedValue()
        context.theme.resolveAttribute(android.R.attr.selectableItemBackgroundBorderless, v, true)
        setBackgroundResource(v.resourceId)
        setOnClickListener(hace)
    }

    fun mostrar(titulo: String?, e: Documento.Estado) {
        val hay = e.paginas > 0
        nombre.text = titulo ?: context.getString(R.string.app)
        pagina.text = if (hay) context.getString(R.string.pagina_de, e.pagina, e.paginas) else ""
        pagina.visibility = if (hay) VISIBLE else GONE
        if (!hay && buscando) dejarDeBuscar()
        sePuedeFirmar = hay && !e.firmado
        buscar.visibility = if (hay && !buscando) VISIBLE else GONE
        firmar.visibility = if (sePuedeFirmar && !buscando) VISIBLE else GONE
    }

    fun contar() {
        cuenta.text = doc.texto(Documento.CUENTA)
    }

    private fun otro(adelante: Boolean) {
        doc.con { Nucleo.otroHallazgo(it, adelante) }
    }

    private fun turnar(busca: Boolean) {
        for (v in listOf(volver, campo, cuenta, anterior, siguiente)) v.visibility = if (busca) VISIBLE else GONE
        for (v in listOf(titulos, buscar, mas)) v.visibility = if (busca) GONE else VISIBLE
        firmar.visibility = if (sePuedeFirmar && !busca) VISIBLE else GONE
        alCambiarBusqueda(busca)
    }

    fun buscar() {
        campo.setText(doc.texto(Documento.PARA_BUSCAR))
        turnar(true)
        doc.con { Nucleo.buscar(it, campo.text.toString()) }
        campo.requestFocus()
        campo.selectAll()
        teclado(true)
    }

    fun dejarDeBuscar() {
        teclado(false)
        turnar(false)
        doc.con(Nucleo::dejarDeBuscar)
    }

    private fun teclado(si: Boolean) {
        val t = context.getSystemService(InputMethodManager::class.java)
        if (si) campo.post { t.showSoftInput(campo, 0) } else t.hideSoftInputFromWindow(windowToken, 0)
    }

    private companion object {
        const val ALTO = 60
    }
}

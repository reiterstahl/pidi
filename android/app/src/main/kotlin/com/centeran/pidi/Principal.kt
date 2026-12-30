package com.centeran.pidi

import android.app.Activity
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Rect
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.text.InputType
import android.view.ActionMode
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
import android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
import android.widget.ArrayAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.PopupMenu
import android.widget.TextView
import android.widget.Toast
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import java.util.Locale
import kotlin.concurrent.thread

/** Lo que devuelva GAUDI al terminar, si alguna vez lo hace. */
internal const val DE_GAUDI = 3
private const val CARPETA = 4

/** La pantalla de un documento. */
class Principal : Activity() {
    internal lateinit var doc: Documento
        private set
    private lateinit var barra: Barra
    internal lateinit var franja: Franja
        private set
    internal lateinit var pie: LinearLayout
        private set
    internal lateinit var firmar: Firmar
        private set
    internal lateinit var hoja: Hoja
        private set
    private lateinit var cartel: Cartel
    private var elegido: ActionMode? = null
    private var titulo: String? = null

    override fun onCreate(guardado: Bundle?) {
        super.onCreate(guardado)
        // Al girar o cambiar de tema, el documento sigue abierto.
        val antes = lastNonConfigurationInstance as? Guardado
        doc = antes?.doc ?: nuevo()
        titulo = antes?.titulo
        armar()
        doc.pantalla = ::reflejar
        if (antes != null) {
            reflejar(Nucleo.TODO)
            return
        }
        firmar.limpiar()
        val origen = guardado?.getString(ORIGEN)?.let(Uri::parse) ?: pedido(intent)
        doc.pagina = guardado?.getInt(PAGINA) ?: 0
        if (origen != null) abrir(origen) else doc.con(Nucleo::bienvenida)
        // Android puede cerrar a Pidi mientras la persona firma en GAUDI.
        doc.esperando = guardado?.getBoolean(ESPERANDO) == true
    }

    private class Guardado(val doc: Documento, val titulo: String?)

    @Deprecated("La única que sirve sin agregar bibliotecas")
    override fun onRetainNonConfigurationInstance(): Any = Guardado(doc, titulo)

    private fun nuevo(): Documento {
        val m = resources.displayMetrics
        return Documento(Locale.getDefault().language != "es", m.widthPixels, m.heightPixels, ppp(resources))
    }

    override fun onNewIntent(nuevo: Intent) {
        super.onNewIntent(nuevo)
        pedido(nuevo)?.let(::abrir)
    }

    override fun onSaveInstanceState(aca: Bundle) {
        super.onSaveInstanceState(aca)
        doc.origen?.let { aca.putString(ORIGEN, it.toString()) }
        aca.putInt(PAGINA, doc.estado().pagina)
        aca.putBoolean(ESPERANDO, doc.esperando)
    }

    override fun onDestroy() {
        elegido?.finish()
        firmar.soltar()
        doc.pantalla = null
        if (!isChangingConfigurations) doc.soltar()
        super.onDestroy()
    }

    override fun onResume() {
        super.onResume()
        firmar.volvio()
    }

    // --- Armar -----------------------------------------------------------------------------------

    private fun armar() {
        barra = Barra(this, doc).apply {
            alPedirMenu = ::menu
            alCambiarBusqueda = { atenderVolver() }
            alFirmar = { firmar.empezar() }
        }
        franja = Franja(this)
        hoja = Hoja(this, doc).apply {
            alTocarEnlace = { if (it == SENA) firmar.tocaronLaSena() else preguntarEnlace(it) }
            alElegir = ::ofrecerCopiar
            alSoltar = { elegido?.finish() }
        }
        cartel = Cartel(this, doc).apply { alAbrir = ::elegirArchivo }
        val lugar = FrameLayout(this).apply {
            addView(hoja)
            addView(cartel)
        }
        pie = LinearLayout(this).apply {
            setBackgroundColor(getColor(R.color.panel))
            visibility = View.GONE
        }
        firmar = Firmar(this, franja, pie, hoja)
        val todo = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(getColor(R.color.fondo))
            addView(barra, LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
            addView(franja, LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
            addView(lugar, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))
            addView(pie, LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT)
        }
        setContentView(todo)
        bordes(todo, lugar)
    }

    /** La barra pinta detrás de la hora y la batería, y nada queda debajo de los bordes del sistema. */
    @Suppress("DEPRECATION")
    private fun bordes(todo: View, lugar: View) {
        val claro = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK != Configuration.UI_MODE_NIGHT_YES
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false)
            val barras = APPEARANCE_LIGHT_STATUS_BARS or APPEARANCE_LIGHT_NAVIGATION_BARS
            window.insetsController?.setSystemBarsAppearance(if (claro) barras else 0, barras)
        } else {
            var como = View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or
                View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
            if (claro) como = como or View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
            window.decorView.systemUiVisibility = como
        }
        window.statusBarColor = 0
        window.navigationBarColor = 0
        todo.setOnApplyWindowInsetsListener { _, b ->
            if (Build.VERSION.SDK_INT >= 30) {
                val s = b.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                repartir(lugar, Rect(s.left, s.top, s.right, s.bottom))
                // Solo lo que se escribe tiene que correrse: la página no se mueve por el teclado.
                val teclado = b.getInsets(WindowInsets.Type.ime()).bottom
                cartel.setPadding(0, 0, 0, (teclado - s.bottom).coerceAtLeast(0))
                WindowInsets.CONSUMED
            } else {
                repartir(lugar, Rect(b.systemWindowInsetLeft, b.systemWindowInsetTop, b.systemWindowInsetRight, b.systemWindowInsetBottom))
                b.consumeSystemWindowInsets()
            }
        }
    }

    /** Los bordes del teléfono los respeta lo que esté primero arriba y lo que esté último abajo. */
    private fun repartir(lugar: View, s: Rect) {
        val hayBarra = barra.visibility == View.VISIBLE
        val hayPie = pie.visibility == View.VISIBLE
        val aire = resources.dp(16)
        barra.setPadding(s.left, s.top, s.right, 0)
        franja.bordes(s.left, if (hayBarra) 0 else s.top, s.right)
        lugar.setPadding(s.left, 0, s.right, if (hayPie) 0 else s.bottom)
        pie.setPadding(s.left + aire, resources.dp(12), s.right + aire, resources.dp(12) + s.bottom)
    }

    /** Apareció o se fue algo de arriba o de abajo. */
    fun acomodar() = window.decorView.requestApplyInsets()

    /** Al colocar la seña, lo de arriba es qué hacer y cómo salir: la barra no hace falta. */
    fun ocuparPantalla(si: Boolean) {
        if (si && barra.buscando) barra.dejarDeBuscar()
        barra.visibility = if (si) View.GONE else View.VISIBLE
        atenderVolver()
    }

    fun tituloDelDocumento() = titulo ?: "PDF"

    private fun reflejar(cambios: Int) {
        if (cambios and Nucleo.ESTADO != 0) {
            val e = doc.estado()
            if (doc.pagina > 1 && e.paginas > 0) {
                val a = doc.pagina
                doc.pagina = 0
                doc.con { Nucleo.saltar(it, a) }
            }
            barra.mostrar(titulo, e)
            hoja.estado(e)
            firmar.reflejar()
        }
        if (cambios and Nucleo.AVISO != 0) cartel.sincronizar()
        if (cambios and Nucleo.CUENTA != 0) barra.contar()
        if (cambios and Nucleo.HOJAS != 0) hoja.sincronizar()
        if (cambios and Nucleo.COPIA != 0) guardarCopia()
    }

    // --- Abrir -----------------------------------------------------------------------------------

    @Suppress("DEPRECATION")
    private fun pedido(i: Intent): Uri? = when (i.action) {
        Intent.ACTION_VIEW -> i.data
        Intent.ACTION_SEND -> i.getParcelableExtra(Intent.EXTRA_STREAM)
        else -> null
    }

    internal fun abrir(de: Uri) {
        elegido?.finish()
        firmar.otroDocumento()
        doc.origen = de
        val para = doc
        thread(name = "abrir") {
            val r = recibir(applicationContext, de)
            // Puede ser la copia que firmó GAUDI. Si está bien, lo que se abre es la que quedó guardada.
            val vuelta = if (r == null || Entrega.esLaFirmada(de)) null else firmar.recibir(r.archivo)
            runOnUiThread {
                when {
                    // Mientras tanto se cerró, o se pidió otro.
                    isDestroyed || para.origen != de -> r?.archivo?.close()
                    vuelta?.como == "bien" -> {
                        r?.archivo?.close()
                        abrir(Entrega.firmada(this))
                    }
                    r == null -> cartel.mostrar(
                        getString(R.string.no_se_pudo), getString(R.string.no_se_pudo_detalle), false,
                    )
                    else -> {
                        titulo = r.nombre
                        cartel.visibility = View.GONE
                        para.quedarse(r.archivo.dup())
                        para.con { Nucleo.abrir(it, r.nombre, r.archivo.detachFd()) }
                        vuelta?.let(firmar::contar)
                    }
                }
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun elegirArchivo() {
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/pdf")
        try {
            startActivityForResult(i, ELEGIR)
        } catch (_: ActivityNotFoundException) {
            decir(R.string.sin_lector)
        }
    }

    @Deprecated("La única que sirve sin agregar bibliotecas")
    override fun onActivityResult(cual: Int, como: Int, datos: Intent?) {
        if (cual == ELEGIR && como == RESULT_OK) {
            doc.pagina = 0
            datos?.data?.let(::abrir)
        }
        if (cual == GUARDAR && como == RESULT_OK) datos?.data?.let(firmar::guardarEn)
        if (cual == CARPETA && como == RESULT_OK) datos?.data?.let(firmar::permitir)
        if (cual == DE_GAUDI && como == RESULT_OK) datos?.data?.let(::abrir)
    }

    @Suppress("DEPRECATION")
    fun elegirDondeGuardar(nombre: String) {
        val i = Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
            .setType("application/pdf").putExtra(Intent.EXTRA_TITLE, nombre)
        try {
            startActivityForResult(i, GUARDAR)
        } catch (_: ActivityNotFoundException) {
            decir(R.string.sin_lector)
        }
    }

    @Suppress("DEPRECATION")
    fun pedirCarpeta() = try {
        startActivityForResult(Carpeta.pedirla(), CARPETA)
    } catch (_: ActivityNotFoundException) {
        decir(R.string.sin_lector)
    }

    // --- El menú ---------------------------------------------------------------------------------

    private fun menu(p: PopupMenu) {
        val e = doc.estado()
        fun renglon(dice: Int, hace: () -> Unit) = p.menu.add(dice).setOnMenuItemClickListener {
            hace()
            true
        }
        renglon(R.string.abrir_otro, ::elegirArchivo)
        if (e.conIndice) renglon(R.string.marcadores) { mostrarMarcadores(this, doc) }
        if (e.paginas > 1) renglon(R.string.ir_a) { irA(e) }
        if (Quien.guardado(this) != null) renglon(R.string.mis_datos) { firmar.pedirQuien(null) }
        renglon(R.string.acerca, ::acerca)
    }

    private fun irA(e: Documento.Estado) {
        val campo = EditText(this).apply {
            inputType = InputType.TYPE_CLASS_NUMBER
            hint = "1 – ${e.paginas}"
        }
        val marco = FrameLayout(this).apply {
            setPadding(resources.dp(20), resources.dp(8), resources.dp(20), 0)
            addView(campo)
        }
        val d = AlertDialog.Builder(this)
            .setTitle(R.string.ir_a)
            .setView(marco)
            .setNegativeButton(R.string.cancelar, null)
            .setPositiveButton(R.string.ir) { _, _ ->
                campo.text.toString().toIntOrNull()?.let { n -> doc.con { Nucleo.saltar(it, n) } }
            }
            .create()
        campo.setOnEditorActionListener { _, _, e ->
            if (e == null || e.action == KeyEvent.ACTION_DOWN) d.getButton(AlertDialog.BUTTON_POSITIVE).performClick()
            true
        }
        d.show()
        campo.requestFocus()
        @Suppress("DEPRECATION")
        d.window?.setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)
    }

    private fun acerca() {
        AlertDialog.Builder(this)
            .setTitle(R.string.app)
            .setMessage(getString(R.string.acerca_detalle, BuildConfig.VERSION_NAME))
            .setPositiveButton(R.string.entendido, null)
            .setNeutralButton(R.string.la_web) { _, _ -> navegar(getString(R.string.pagina_web)) }
            .setNegativeButton(R.string.licencias) { _, _ -> licencias() }
            .show()
    }

    /** Es largo: se arma un párrafo por renglón de una lista, que solo dibuja los que se ven. */
    private fun licencias() {
        val partes = assets.open("LICENCIAS.txt").bufferedReader().use { it.readText() }.split("\n\n")
        val lista = object : ArrayAdapter<String>(this, 0, partes) {
            override fun isEnabled(n: Int) = false
            override fun getView(n: Int, v: View?, en: ViewGroup) = (v as? TextView ?: texto(
                this@Principal, "", 13f, R.color.detalle,
            ).apply { setPadding(resources.dp(24), resources.dp(6), resources.dp(24), resources.dp(6)) })
                .apply { text = partes[n] }
        }
        AlertDialog.Builder(this).setTitle(R.string.licencias).setAdapter(lista, null)
            .setPositiveButton(R.string.entendido, null).show()
    }

    // --- Enlaces ---------------------------------------------------------------------------------

    /** En un teléfono no se puede mirar a dónde lleva antes de tocarlo: se muestra y se pregunta. */
    private fun preguntarEnlace(direccion: String) {
        AlertDialog.Builder(this)
            .setTitle(R.string.seguir_enlace)
            .setMessage(direccion)
            .setNegativeButton(R.string.cancelar, null)
            .setPositiveButton(R.string.entrar) { _, _ -> navegar(direccion) }
            .show()
    }

    fun navegar(direccion: String) {
        val u = Uri.parse(direccion)
        val como = if (u.scheme.equals("mailto", true)) Intent.ACTION_SENDTO else Intent.ACTION_VIEW
        try {
            startActivity(Intent(como, u.normalizeScheme()).addCategory(Intent.CATEGORY_BROWSABLE))
        } catch (_: ActivityNotFoundException) {
            decir(R.string.no_se_abrio)
        }
    }

    // --- Lo elegido ------------------------------------------------------------------------------

    private fun ofrecerCopiar() {
        if (elegido != null) return
        elegido = hoja.startActionMode(object : ActionMode.Callback2() {
            override fun onCreateActionMode(m: ActionMode, menu: Menu): Boolean {
                menu.add(0, COPIAR, 0, R.string.copiar)
                menu.add(0, TODO_EL_TEXTO, 1, R.string.elegir_todo)
                menu.add(0, BUSCAR, 2, R.string.buscar)
                return true
            }

            /** Al lado de lo elegido. */
            override fun onGetContentRect(m: ActionMode, v: View, lugar: Rect) {
                hoja.resaltado()?.let(lugar::set) ?: super.onGetContentRect(m, v, lugar)
            }

            override fun onPrepareActionMode(m: ActionMode, menu: Menu) = false

            override fun onActionItemClicked(m: ActionMode, i: MenuItem): Boolean {
                when (i.itemId) {
                    COPIAR -> {
                        if (!doc.con(Nucleo::copiar)) decir(R.string.no_copiable)
                        m.finish()
                    }
                    TODO_EL_TEXTO -> {
                        doc.con(Nucleo::elegirTodo)
                        m.invalidateContentRect()
                    }
                    BUSCAR -> {
                        barra.buscar()
                        m.finish()
                    }
                }
                return true
            }

            override fun onDestroyActionMode(m: ActionMode) {
                elegido = null
                doc.con(Nucleo::soltarSeleccion)
            }
        }, ActionMode.TYPE_FLOATING)
    }

    private fun guardarCopia() {
        val texto = doc.texto(Documento.COPIA)
        val html = doc.texto(Documento.COPIA_CON_FORMATO)
        // El portapapeles viaja entre programas, y Android corta en un mega lo que pasa de uno a otro.
        val c = when {
            texto.isEmpty() || texto.length > COPIA_MAXIMA -> return decir(R.string.demasiado)
            html.isEmpty() || html.length > COPIA_MAXIMA -> ClipData.newPlainText("PDF", texto)
            else -> ClipData.newHtmlText("PDF", texto, html)
        }
        getSystemService(ClipboardManager::class.java).setPrimaryClip(c)
        // Desde Android 13 lo dice el sistema.
        if (Build.VERSION.SDK_INT < 33) decir(R.string.copiado)
    }

    fun decir(que: Int) = Toast.makeText(this, que, Toast.LENGTH_LONG).show()

    // --- Volver ----------------------------------------------------------------------------------

    private var alVolver: OnBackInvokedCallback? = null

    /** «Volver» deja de buscar o de colocar la seña. Si no, sale de Pidi como de cualquier aplicación. */
    private fun atenderVolver() {
        if (Build.VERSION.SDK_INT < 33) return
        alVolver?.let(onBackInvokedDispatcher::unregisterOnBackInvokedCallback)
        val hay = barra.buscando || barra.visibility != View.VISIBLE
        alVolver = if (hay) OnBackInvokedCallback { dejarLoQueSeHace() } else null
        alVolver?.let {
            onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, it)
        }
    }

    @Suppress("DEPRECATION", "GestureBackNavigation")
    @Deprecated("Solo hasta Android 12")
    override fun onBackPressed() {
        if (!dejarLoQueSeHace()) super.onBackPressed()
    }

    private fun dejarLoQueSeHace(): Boolean {
        if (firmar.colocando) firmar.cancelar() else if (barra.buscando) barra.dejarDeBuscar() else return false
        return true
    }

    private companion object {
        const val ORIGEN = "origen"
        const val PAGINA = "pagina"
        const val ESPERANDO = "esperando"
        const val ELEGIR = 1
        const val GUARDAR = 2

        /** Lo que contesta el núcleo cuando se toca la seña de una firma. */
        const val SENA = "firma"
        const val COPIAR = 1
        const val TODO_EL_TEXTO = 2
        const val BUSCAR = 3
        const val COPIA_MAXIMA = 200_000
    }
}

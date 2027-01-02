package com.centeran.pidi

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.system.ErrnoException
import android.system.Os
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.text.method.DigitsKeyListener
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.PopupMenu
import android.widget.TextView
import java.io.IOException
import java.nio.ByteBuffer
import java.text.DateFormat
import java.util.Date
import java.util.Locale

/**
 * Firmar con GAUDI Móvil, de punta a punta: quién firma, dónde va la seña, la entrega, y qué se dice de lo que vuelve.
 * El PIN y la firma son cosa de GAUDI: acá no pasan nunca.
 */
class Firmar(
    private val a: Principal,
    private val franja: Franja,
    private val pie: LinearLayout,
    private val hoja: Hoja,
) {
    private val doc get() = a.doc
    private val copias = Copias(a)
    private val carpeta = Carpeta(a)
    private val ingles = Locale.getDefault().language != "es"

    /** Mientras se coloca la seña. */
    private var sesion = 0L
    private var quien: Quien? = null
    private var diseno = 0
    private val muestras = HashMap<Int, Bitmap>()
    private var abriendo = false
    private var pidiendoComprobar = false
    private var buscando = false

    /** La carpeta que eligió no era la de GAUDI. */
    private var eraOtra = false

    /** Lo que volvió de GAUDI y no sirvió: qué decir arriba. */
    private var rechazo: Int? = null
    internal var panel: Panel? = null
        private set

    val colocando: Boolean get() = hoja.sena != null

    private fun ui(que: () -> Unit) = a.runOnUiThread { if (!a.isDestroyed) que() }

    private fun abrirPanel(arma: Panel.() -> Unit) {
        panel?.dismiss()
        panel = Panel(a).apply(arma).also(Panel::show)
    }

    // --- Lo que se ve ----------------------------------------------------------------------------

    fun reflejar() {
        val e = doc.estado()
        val c = doc.comprobacion
        val r = rechazo
        when {
            colocando -> franja.mostrar(
                Franja.Tono.GUIA, a.getString(R.string.coloca), a.getString(R.string.coloca_detalle), null, ::cancelar,
            )
            r != null -> franja.mostrar(Franja.Tono.MAL, a.getString(R.string.no_guardada), a.getString(r))
            doc.esperando -> franja.mostrar(
                Franja.Tono.NEUTRA, a.getString(R.string.todavia_no), a.getString(R.string.todavia_no_detalle), ::volvio,
            )
            !e.firmado -> franja.esconder()
            c == null -> {
                franja.mostrar(Franja.Tono.NEUTRA, a.getString(R.string.firmado), a.getString(R.string.comprobando))
                comprobar()
            }
            c.consultando ->
                franja.mostrar(Franja.Tono.NEUTRA, enUnRenglon(c), a.getString(R.string.consultando), ::detallar)
            else -> franja.mostrar(c.como.tono, enUnRenglon(c), a.getString(c.como.corto), ::detallar)
        }
        pie.visibility = when {
            colocando -> View.VISIBLE
            e.paginas > 0 && Entrega.esLaFirmada(doc.origen) -> {
                mostrarAcciones()
                View.VISIBLE
            }
            else -> View.GONE
        }
        a.acomodar()
    }

    private fun enUnRenglon(c: Comprobacion): String {
        val n = c.quienes.map { it.nombre }.distinct()
        if (c.como.tono == Franja.Tono.MAL) return a.getString(R.string.alterada_titulo)
        if (n.isEmpty() || c.como == Comprobacion.Como.NO_SE_SABE) return a.getString(R.string.firmado)
        if (c.como == Comprobacion.Como.DESCONOCIDA) return a.getString(R.string.dice_firmado, n.joinToString())
        return when (n.size) {
            1 -> a.getString(R.string.firmado_por, n[0])
            2 -> a.getString(R.string.firmado_por_dos, n[0], n[1])
            else -> a.getString(R.string.firmado_por_varios, n[0], (n.size - 1).toString())
        }
    }

    private fun comprobar() {
        val archivo = doc.archivo ?: return
        if (pidiendoComprobar) return
        pidiendoComprobar = true
        doc.usado = true
        val para = doc
        // Mientras tanto pudo abrirse otro.
        fun contar(c: Comprobacion) = ui {
            pidiendoComprobar = false
            if (para.archivo === archivo) para.comprobacion = c
            reflejar()
        }
        Firma.HILO.execute {
            val c = Comprobacion.hacer(archivo, false)
            contar(c)
            if (!c.consultando) return@execute
            // El suyo, para que no importe si se cierra el documento antes de que contesten.
            val otro = try {
                archivo.dup()
            } catch (_: IOException) {
                return@execute contar(Comprobacion(c.como, c.quienes, c.fallo, true))
            }
            Firma.EN_LINEA.execute { otro.use { contar(Comprobacion.hacer(it, true)) } }
        }
    }

    /** Lo que se sabe de las firmas. */
    private fun detallar() {
        val c = doc.comprobacion ?: return
        abrirPanel {
            val bien = c.como.tono == Franja.Tono.BIEN
            val sinConfirmar = c.como == Comprobacion.Como.SIN_CONFIRMAR
            titulo(if (bien && c.quienes.size > 1) R.string.valen else c.como.titulo, c.como.tono.icono)
            if (c.como.largo != 0) decir(
                when {
                    c.fallo?.cual == "clave" -> R.string.fallo_clave
                    sinConfirmar && c.consultando -> R.string.consultando_detalle
                    else -> c.como.largo
                },
                14,
            )
            if (!c.fallo?.detalle.isNullOrEmpty()) dato(R.string.motivo, c.fallo.detalle)
            for (q in c.quienes) {
                dato(if (c.como == Comprobacion.Como.DESCONOCIDA) R.string.dice_ser else R.string.firmo, q.nombre)
                if (q.numero.isNotEmpty()) dato(tipo(q.tipo), q.numero)
                if (q.hora > 0) {
                    val cuando = DateFormat.getDateTimeInstance(DateFormat.LONG, DateFormat.SHORT)
                    dato(R.string.cuando, cuando.format(Date(q.hora * 1000)))
                }
                if (q.emisor.isNotEmpty()) dato(R.string.certificado_de, q.emisor)
            }
            if (bien) {
                dato(R.string.desde_que_se_firmo, a.getString(R.string.no_cambio))
                val hoy = c.como == Comprobacion.Como.CONFIRMADA
                dato(R.string.si_fue_anulado, a.getString(if (hoy) R.string.no_esta_anulado else R.string.no_estaba_anulado))
            }
            if (sinConfirmar && c.enLinea) boton(R.string.preguntar_otra_vez, true, 20) {
                doc.comprobacion = null
                reflejar()
            }
            boton(R.string.entendido, false, if (sinConfirmar && c.enLinea) 10 else 20)
        }
    }

    private fun tipo(dice: String) = when (dice) {
        "DIMEX" -> R.string.dimex
        "DIDI" -> R.string.didi
        "Cédula" -> R.string.cedula
        else -> R.string.identificacion
    }

    /** Para la gente, la seña es la firma: tocarla cuenta lo que se sabe. Pero una seña sola no prueba nada. */
    fun tocaronLaSena() {
        if (doc.estado().firmado) return detallar()
        abrirPanel {
            titulo(R.string.sena_sola, R.drawable.ojo)
            decir(R.string.sena_sola_detalle, 14)
            boton(R.string.entendido, false, 20)
        }
    }

    // --- Quién firma -----------------------------------------------------------------------------

    /** Pide los datos, o los corrige. `borrar` solo tiene sentido si ya hay. */
    fun pedirQuien(seguir: ((Quien) -> Unit)?) {
        val antes = Quien.guardado(a)
        var tipo = antes?.tipo ?: 0
        abrirPanel {
            titulo(R.string.quien)
            decir(R.string.quien_detalle)
            val rotulo = texto(a, a.getString(Quien.TIPOS[tipo]), 14f, R.color.texto, true)
            val numero = campo(InputType.TYPE_CLASS_PHONE).apply {
                keyListener = DigitsKeyListener.getInstance("0123456789-")
                imeOptions = EditorInfo.IME_ACTION_NEXT or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
                addTextChangedListener(Forma(this) { tipo })
                setText(antes?.numero.orEmpty())
            }
            val otro = texto(a, a.getString(R.string.otro_documento), 14f, R.color.detalle).apply {
                minHeight = resources.dp(48)
                gravity = Gravity.CENTER_VERTICAL or Gravity.END
                setOnClickListener { v ->
                    PopupMenu(a, v, Gravity.END).apply {
                        Quien.TIPOS.forEachIndexed { n, dice ->
                            menu.add(dice).setOnMenuItemClickListener {
                                tipo = n
                                rotulo.setText(dice)
                                numero.setText("")
                                true
                            }
                        }
                    }.show()
                }
            }
            poner(LinearLayout(a).apply {
                gravity = Gravity.CENTER_VERTICAL
                addView(rotulo, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
                addView(otro)
            }, 6)
            poner(numero)
            poner(texto(a, a.getString(R.string.nombre), 14f, R.color.texto, true), 14)
            val nombre = campo(InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_WORDS or InputType.TYPE_TEXT_VARIATION_PERSON_NAME).apply {
                imeOptions = EditorInfo.IME_ACTION_DONE or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
                setText(antes?.nombre.orEmpty())
            }
            poner(nombre, 6)
            val error = texto(a, "", 14f, R.color.mal_icono).apply {
                visibility = View.GONE
                accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
            }
            poner(error, 8)
            for (c in listOf(numero, nombre)) c.alCambiar { error.visibility = View.GONE }
            decir(R.string.quien_guarda, 10, 14f)
            poner(boton(a, if (seguir == null) R.string.guardar else R.string.seguir, true) {
                val bien = Firma.persona(nombre.text.toString(), tipo, numero.text.toString())
                if (bien.isEmpty()) {
                    // El número solo ya dice cuál de los dos falta.
                    val elNumero = Firma.persona("A B", tipo, numero.text.toString()).isEmpty()
                    error.setText(if (elNumero) R.string.falta_numero else R.string.falta_nombre)
                    error.visibility = View.VISIBLE
                    (if (elNumero) numero else nombre).requestFocus()
                } else {
                    val (n, id) = bien.split('\n')
                    val q = Quien(n, tipo, id)
                    q.guardar(a)
                    dismiss()
                    seguir?.invoke(q)
                }
            }, 14)
            if (seguir == null && antes != null) boton(R.string.borrar_datos, false) { Quien.borrar(a) }
            if (seguir != null) setOnCancelListener { if (!colocando) cerrarSesion() }
        }
    }

    private fun campo(tipo: Int) = EditText(a).apply {
        background = redondeado(a, R.color.panel, 10).apply { setStroke(resources.dp(1), a.getColor(R.color.borde)) }
        setPadding(resources.dp(14), 0, resources.dp(14), 0)
        textSize = 17f
        inputType = tipo
        setSingleLine()
        // Después de pedir un solo renglón, que si no la borra.
        minHeight = resources.dp(50)
        importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
    }

    private fun EditText.alCambiar(hacer: () -> Unit) = addTextChangedListener(object : TextWatcher {
        override fun beforeTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
        override fun onTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
        override fun afterTextChanged(s: Editable) = hacer()
    })

    /** Le va dando forma al número: 1-2345-6789. */
    private class Forma(private val campo: EditText, private val tipo: () -> Int) : TextWatcher {
        private var propio = false
        override fun beforeTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
        override fun onTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
        override fun afterTextChanged(s: Editable) {
            if (propio) return
            val r = Firma.forma(tipo(), s.toString(), campo.selectionStart)
            val bien = r.substringBeforeLast(' ')
            if (bien == s.toString()) return
            propio = true
            campo.setText(bien)
            campo.setSelection(r.substringAfterLast(' ').toInt().coerceIn(0, campo.text.length))
            propio = false
        }
    }

    // --- Colocar la seña -------------------------------------------------------------------------

    private fun hayGaudi() = try {
        a.packageManager.getPackageInfo(GAUDI, 0)
        true
    } catch (_: PackageManager.NameNotFoundException) {
        false
    }

    private fun faltaGaudi() = abrirPanel {
        titulo(R.string.sin_gaudi)
        decir(R.string.sin_gaudi_detalle)
        boton(R.string.ir_a_la_tienda, true, 20) {
            try {
                a.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=$GAUDI")))
            } catch (_: ActivityNotFoundException) {
                a.navegar("https://play.google.com/store/apps/details?id=$GAUDI")
            }
        }
        boton(R.string.cancelar, false)
    }

    private fun noSeFirma(f: Fallo) = abrirPanel {
        titulo(R.string.no_se_firma, R.drawable.ojo)
        decir(explicar(f), 14)
        if (f.detalle.isNotEmpty()) dato(R.string.motivo, f.detalle)
        boton(R.string.entendido, false, 20)
    }

    fun empezar() {
        if (abriendo || colocando) return
        if (!hayGaudi()) return faltaGaudi()
        val archivo = doc.archivo ?: return
        if (!doc.sigueIgual()) return noSeFirma(Fallo("cambio", ""))
        abriendo = true
        doc.usado = true
        Firma.HILO.execute {
            val r = runCatching {
                val s = leerRespuesta(Firma.abrir(archivo.fd))[0].toLong()
                s to Firma.medidas(s)
            }
            a.runOnUiThread {
                abriendo = false
                val (s, medidas) = r.getOrElse { f ->
                    if (!a.isDestroyed) noSeFirma(f as? Fallo ?: Fallo("otro", ""))
                    return@runOnUiThread
                }
                sesion = s
                if (a.isDestroyed || doc.archivo !== archivo) return@runOnUiThread cerrarSesion()
                val q = Quien.guardado(a)
                if (q != null) colocar(q, medidas) else pedirQuien { colocar(it, medidas) }
            }
        }
    }

    private fun disenos() = Firma.disenos(ingles).lines().map { it.substringBefore('\t') to it.substringAfter('\t') }

    private fun colocar(q: Quien, medidas: FloatArray) {
        quien = q
        diseno = disenos().indexOfFirst { it.first == disenoGuardado(a) }.coerceAtLeast(0)
        a.ocuparPantalla(true)
        hoja.colocar(Sena(a.resources, medidas))
        armarPie()
        elegir(diseno)
        reflejar()
    }

    /** Se deja de colocar. El documento queda como estaba. */
    fun cancelar() {
        if (!colocando) return
        hoja.colocar(null)
        a.ocuparPantalla(false)
        cerrarSesion()
        reflejar()
    }

    private fun cerrarSesion() {
        val s = sesion
        sesion = 0
        muestras.clear()
        if (s != 0L) Firma.HILO.execute { Firma.cerrar(s) }
    }

    fun soltar() {
        panel?.dismiss()
        panel = null
        cerrarSesion()
    }

    /** Se va a abrir otro documento. */
    fun otroDocumento() {
        cancelar()
        rechazo = null
        doc.esperando = false
    }

    private lateinit var enChico: ImageView
    private lateinit var comoSeLlama: TextView
    private lateinit var firmarYa: Button

    private fun armarPie() {
        pie.removeAllViews()
        val r = a.resources
        enChico = ImageView(a).apply { setBackgroundColor(0xFFFFFFFF.toInt()) }
        comoSeLlama = texto(a, "", 16f, R.color.texto, true)
        val elige = LinearLayout(a).apply {
            gravity = Gravity.CENTER_VERTICAL
            background = tocable(a, R.color.boton, 12)
            setPadding(r.dp(9), r.dp(8), r.dp(14), r.dp(8))
            addView(enChico, r.dp(111), r.dp(40))
            addView(LinearLayout(a).apply {
                orientation = LinearLayout.VERTICAL
                addView(texto(a, a.getString(R.string.diseno), 13f, R.color.detalle))
                addView(comoSeLlama)
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginStart = r.dp(12) })
            addView(ImageView(a).apply { setImageResource(R.drawable.subir) }, r.dp(22), r.dp(22))
            setOnClickListener { elegirDiseno() }
        }
        firmarYa = boton(a, R.string.firmar_con_gaudi, true, ::preparar)
        pie.orientation = LinearLayout.VERTICAL
        pie.addView(elige, MATCH_PARENT, WRAP_CONTENT)
        pie.addView(firmarYa, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = r.dp(12) })
    }

    private fun elegir(cual: Int) {
        diseno = cual
        val (clave, nombre) = disenos()[cual]
        guardarDiseno(a, clave)
        comoSeLlama.text = nombre
        val q = quien ?: return
        // La chica ya está casi siempre: se la muestra mientras se dibuja la nítida.
        muestras[cual]?.let {
            enChico.setImageBitmap(it)
            hoja.sena?.dibujo = it
            hoja.invalidate()
        }
        dibujar(q, cual, NITIDA) {
            if (diseno == cual) {
                enChico.setImageBitmap(it)
                hoja.sena?.dibujo = it
                hoja.invalidate()
            }
        }
    }

    private fun dibujar(q: Quien, cual: Int, escala: Int, listo: (Bitmap) -> Unit) {
        val s = sesion
        Firma.HILO.execute {
            // Si se canceló mientras esperaba su turno, la sesión ya no está.
            if (s == 0L || s != sesion) return@execute
            val m = runCatching { dibujarSena(a, s, q, cual, escala) }.getOrNull() ?: return@execute
            ui { if (s == sesion) listo(m) }
        }
    }

    private fun elegirDiseno() = abrirPanel {
        val q = quien ?: return@abrirPanel
        titulo(R.string.elegi_diseno)
        disenos().withIndex().chunked(3).forEach { fila ->
            val l = LinearLayout(a)
            for ((n, d) in fila) {
                val elegido = n == diseno
                val foto = ImageView(a).apply {
                    setBackgroundColor(0xFFFFFFFF.toInt())
                    adjustViewBounds = true
                    minimumHeight = resources.dp(38)
                    muestras[n]?.let(::setImageBitmap)
                }
                l.addView(LinearLayout(a).apply {
                    orientation = LinearLayout.VERTICAL
                    background = tocable(a, if (elegido) R.color.guia else R.color.panel, 10)
                    setPadding(resources.dp(6), resources.dp(7), resources.dp(6), resources.dp(6))
                    isSelected = elegido
                    addView(foto, MATCH_PARENT, WRAP_CONTENT)
                    addView(texto(a, d.second, 13f, R.color.texto, elegido).apply {
                        gravity = Gravity.CENTER
                        setPadding(0, resources.dp(5), 0, 0)
                    }, MATCH_PARENT, WRAP_CONTENT)
                    setOnClickListener {
                        dismiss()
                        elegir(n)
                    }
                }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
                if (n !in muestras) dibujar(q, n, CHICA) {
                    muestras[n] = it
                    foto.setImageBitmap(it)
                }
            }
            poner(l, 4)
        }
    }

    // --- Entregarla ------------------------------------------------------------------------------

    private fun preparar() {
        val (q, sena) = (quien ?: return) to (hoja.sena ?: return)
        val archivo = doc.archivo ?: return
        firmarYa.isEnabled = false
        firmarYa.setText(R.string.preparando)
        val p = Pedido(a.tituloDelDocumento(), q, diseno, sena.sitio)
        val s = sesion
        Firma.HILO.execute {
            val r = runCatching {
                copias.guardarOriginal(archivo)
                copias.preparar(s, p)
            }
            ui {
                if (r.isSuccess) {
                    cancelar()
                    entregar(p)
                } else {
                    copias.descartar()
                    firmarYa.isEnabled = true
                    firmarYa.setText(R.string.firmar_con_gaudi)
                    noSeFirma(r.exceptionOrNull() as? Fallo ?: Fallo("otro", ""))
                }
            }
        }
    }

    /** Se la da solo a GAUDI, y solo para leer. */
    private fun entregar(p: Pedido) {
        val u = Entrega.paraGaudi(p)
        val i = Intent(Intent.ACTION_SEND).setType("application/pdf").setPackage(GAUDI)
            .putExtra(Intent.EXTRA_STREAM, u)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        i.clipData = ClipData.newRawUri(p.documento, u)
        try {
            // Hoy GAUDI no devuelve nada por acá. Si algún día lo hace, no va a hacer falta buscarla.
            a.startActivityForResult(i, DE_GAUDI)
            doc.esperando = true
            rechazo = null
            reflejar()
        } catch (_: ActivityNotFoundException) {
            faltaGaudi()
        }
    }

    /** Tal como la persona la dejó, sin mandarle la copia de nuevo. */
    private fun abrirGaudi() {
        a.startActivity(a.packageManager.getLaunchIntentForPackage(GAUDI) ?: return faltaGaudi())
    }

    /** La persona volvió a Pidi. Puede que la copia ya esté firmada, que lo haya terminado en otra ventana, o que falte. */
    fun volvio() {
        if (!doc.esperando || buscando) return
        if (copias.pendiente() == null) {
            doc.esperando = false
            return reflejar()
        }
        if (carpeta.permitida() == null) return esperar()
        buscando = true
        val para = doc
        Firma.HILO.execute {
            val v = carpeta.nuevas(copias.preparada).firstNotNullOfOrNull { u ->
                recibir(a, u)?.archivo?.use(::recibir)?.takeIf { it.como != "pendiente" }
            }
            ui {
                buscando = false
                when {
                    !para.esperando -> Unit
                    v == null -> esperar()
                    v.como == "bien" -> {
                        panel?.dismiss()
                        a.abrir(Entrega.firmada(a))
                    }
                    else -> {
                        para.esperando = false
                        contar(v)
                    }
                }
            }
        }
    }

    /** Con la carpeta, la copia firmada se encuentra sola. Sin ella, se ofrece permitirla o compartir la copia a mano. */
    private fun esperar() {
        val p = copias.pendiente() ?: return
        abrirPanel {
            if (carpeta.permitida() == null) {
                titulo(R.string.ya_firmaste)
                decir(R.string.carpeta_detalle)
                decir(if (eraOtra) R.string.carpeta_otra else R.string.carpeta_como)
                boton(R.string.carpeta_permitir, true, 20) { a.pedirCarpeta() }
                boton(R.string.compartir_desde_gaudi, false, 10, ::compartirDesdeGaudi)
            } else {
                titulo(R.string.termina)
                paso(1, R.string.paso_1, R.string.paso_1_detalle)
                paso(2, R.string.paso_2, R.string.paso_2_detalle)
                boton(R.string.ir_a_gaudi, true, 20, ::abrirGaudi)
            }
            boton(R.string.enviar_otra_vez, false) { entregar(p) }
            boton(R.string.descartar_copia, false, 10, ::descartar)
        }
    }

    private fun compartirDesdeGaudi() = abrirPanel {
        titulo(R.string.compartir_desde_gaudi)
        paso(1, R.string.a_mano_1, R.string.a_mano_1_detalle)
        paso(2, R.string.a_mano_2, R.string.a_mano_2_detalle)
        boton(R.string.ir_a_gaudi, true, 20, ::abrirGaudi)
    }

    private fun Panel.paso(n: Int, que: Int, detalle: Int) = poner(LinearLayout(a).apply {
        addView(texto(a, "$n", 15f, R.color.texto, true).apply {
            gravity = Gravity.CENTER
            background = redondeado(a, R.color.guia, 15)
        }, resources.dp(30), resources.dp(30))
        addView(LinearLayout(a).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(resources.dp(14), resources.dp(3), 0, 0)
            addView(texto(a, a.getString(que), 16f, R.color.texto, true))
            addView(texto(a, a.getString(detalle), 14f, R.color.detalle))
        }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
    }, 14)

    /** Lo que eligió como carpeta de GAUDI. Al volver a la pantalla, Pidi busca ahí. */
    fun permitir(cual: Uri) {
        eraOtra = !carpeta.permitir(cual)
    }

    private fun descartar() {
        copias.descartar()
        doc.esperando = false
        rechazo = null
        reflejar()
    }

    // --- Lo que vuelve ---------------------------------------------------------------------------

    /**
     * Si lo que llegó es la copia que se le dio a GAUDI, dice cómo volvió: con «bien» ya quedó guardada. `null` si es
     * cualquier otro documento. Tarda: nunca en el hilo de la pantalla.
     */
    fun recibir(llego: ParcelFileDescriptor): Vuelta? {
        val p = copias.pendiente() ?: return null
        return try {
            copias.leer(copias.preparada).use { preparada ->
                if (!empiezaIgual(preparada, llego)) return null
                val q = p.quien
                val r = Firma.revisar(preparada.fd, llego.fd, q.nombre, q.tipo, q.numero)
                when {
                    r == "ajena" -> null
                    r == "pendiente" -> Vuelta(p, "pendiente", null)
                    r == "bien" -> {
                        copias.recibir(llego, p.documento)
                        Vuelta(p, "bien", null)
                    }
                    else -> {
                        leerRespuesta(r)
                        null
                    }
                }
            }
        } catch (f: Fallo) {
            Vuelta(p, f.cual, f)
        } catch (_: IOException) {
            Vuelta(p, "otro", Fallo("otro", ""))
        }
    }

    class Vuelta(val pedido: Pedido, val como: String, val fallo: Fallo?)

    /** Mira solo el final de lo que se entregó: abrir cualquier otro documento no tiene que demorar por esto. */
    private fun empiezaIgual(preparada: ParcelFileDescriptor, llego: ParcelFileDescriptor): Boolean {
        fun parte(de: ParcelFileDescriptor, desde: Long): ByteBuffer {
            val b = ByteBuffer.allocate(4096)
            while (b.hasRemaining() && Os.pread(de.fileDescriptor, b, desde + b.position()) > 0) continue
            return b.flip() as ByteBuffer
        }
        return try {
            val largo = Os.fstat(preparada.fileDescriptor).st_size
            if (Os.fstat(llego.fileDescriptor).st_size < largo) return false
            val desde = (largo - 4096).coerceAtLeast(0)
            val cuanto = (largo - desde).toInt()
            val (x, y) = parte(preparada, desde) to parte(llego, desde)
            x.limit(cuanto)
            y.limit(minOf(cuanto, y.limit()))
            x == y
        } catch (_: ErrnoException) {
            false
        }
    }

    /** Dice cómo volvió la copia, si no volvió bien. */
    fun contar(v: Vuelta) {
        if (v.como == "pendiente") {
            doc.esperando = true
            reflejar()
            return esperar()
        }
        val f = v.fallo ?: return
        rechazo = when (f.cual) {
            "nombre" -> R.string.no_guardada_nombre
            "persona" -> R.string.no_guardada_persona
            else -> R.string.no_guardada_otra
        }
        reflejar()
        abrirPanel {
            when (f.cual) {
                "nombre" -> {
                    // Es la misma persona, con el nombre que dice su certificado.
                    val bien = v.pedido.quien.copy(nombre = f.detalle)
                    bien.guardar(a)
                    titulo(R.string.no_coinciden)
                    dato(R.string.la_sena_dice, v.pedido.quien.nombre)
                    dato(R.string.tu_firma_dice, f.detalle)
                    decir(R.string.no_coinciden_detalle, 14)
                    boton(R.string.firmar_de_nuevo, true, 18) { rehacer(v.pedido.copy(quien = bien)) }
                }
                "persona" -> {
                    titulo(R.string.otra_persona)
                    dato(R.string.la_sena_dice, v.pedido.quien.nombre)
                    decir(R.string.otra_persona_detalle, 14)
                    boton(R.string.corregir, true, 18) { pedirQuien { q -> rehacer(v.pedido.copy(quien = q)) } }
                }
                else -> {
                    titulo(R.string.otra_cosa, R.drawable.mal)
                    decir(explicar(f), 14)
                    if (f.detalle.isNotEmpty()) dato(R.string.motivo, f.detalle)
                    boton(R.string.volver_a_gaudi, true, 18) { entregar(v.pedido) }
                }
            }
            boton(R.string.descartar, false, 10, ::descartar)
        }
    }

    /** Prepara otra vez la copia, con el mismo original y la seña en el mismo lugar. */
    private fun rehacer(p: Pedido) = Firma.HILO.execute {
        val r = runCatching {
            copias.abrirOriginal().use {
                val s = leerRespuesta(Firma.abrir(it.fd))[0].toLong()
                try {
                    copias.preparar(s, p)
                } finally {
                    Firma.cerrar(s)
                }
            }
        }
        ui { if (r.isSuccess) entregar(p) else noSeFirma(r.exceptionOrNull() as? Fallo ?: Fallo("otro", "")) }
    }

    // --- La firmada ------------------------------------------------------------------------------

    private fun mostrarAcciones() {
        pie.removeAllViews()
        pie.orientation = LinearLayout.HORIZONTAL
        val r = a.resources
        fun mitad(margen: Int) = LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginStart = r.dp(margen) }
        pie.addView(boton(a, R.string.guardar, false) { a.elegirDondeGuardar(copias.nombreDeLaFirmada()) }, mitad(0))
        pie.addView(boton(a, R.string.compartir, true, ::compartir), mitad(12))
    }

    private fun compartir() {
        val u = Entrega.firmada(a)
        val i = Intent(Intent.ACTION_SEND).setType("application/pdf")
            .putExtra(Intent.EXTRA_STREAM, u)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        i.clipData = ClipData.newRawUri(copias.nombreDeLaFirmada(), u)
        val elegir = Intent.createChooser(i, null)
            .putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, arrayOf(ComponentName(a, Principal::class.java)))
        a.startActivity(elegir)
    }

    /** Copia la firmada adonde eligió la persona. */
    fun guardarEn(donde: Uri) = Firma.HILO.execute {
        val bien = try {
            a.contentResolver.openOutputStream(donde, "wt")?.use { copias.firmada.inputStream().use { de -> de.copyTo(it) } } ==
                copias.firmada.length()
        } catch (_: IOException) {
            false
        } catch (_: RuntimeException) {
            // Lo que falle en la aplicación que lo guarda.
            false
        }
        ui { a.decir(if (bien) R.string.guardado else R.string.no_se_guardo) }
    }

    fun limpiar() = Firma.HILO.execute(copias::limpiar)

    companion object {
        /** GAUDI Móvil, del Banco Central, como está en Google Play. Las pruebas ponen otra en su lugar. */
        internal var GAUDI = "com.bccr.fvacanalmovil"
        private const val NITIDA = 4
        private const val CHICA = 2
    }
}

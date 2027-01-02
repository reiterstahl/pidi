package com.centeran.pidi

import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.MessageQueue.OnFileDescriptorEventListener
import android.os.ParcelFileDescriptor
import android.system.Os

/** Lo que se está leyendo. Sigue vivo aunque Android vuelva a armar la pantalla, por ejemplo al girarla. */
class Documento(ingles: Boolean, ancho: Int, alto: Int, ppp: Int) {
    /** Después de este rato sin respuesta, el núcleo deja de mostrar la página anterior. */
    private val espera = 150L

    // PDFium viaja dentro del paquete, al lado del núcleo, y Android lo encuentra por su nombre.
    private var mesa = Nucleo.crear("libpdfium.so", ingles, ancho, alto, ppp)
    private val timbre: ParcelFileDescriptor? =
        Nucleo.timbre(mesa).takeIf { it >= 0 }?.let(ParcelFileDescriptor::adoptFd)
    private val reloj = Handler(Looper.getMainLooper())

    /** Quien lo está mostrando. Recibe qué cambió, con los números de `Nucleo`. */
    var pantalla: ((Int) -> Unit)? = null

    /** De dónde salió, y en qué página hay que dejarlo apenas abra. */
    var origen: Uri? = null
    var pagina = 0

    /** El mismo archivo que lee el núcleo, para firmarlo o comprobar sus firmas, y cómo era al abrirlo. */
    var archivo: ParcelFileDescriptor? = null
        private set
    private var como: Pair<Long, Long>? = null
    var comprobacion: Comprobacion? = null

    /** Se le dio una copia a GAUDI, y falta que vuelva. */
    var esperando = false

    private fun comoEs(a: ParcelFileDescriptor) = Os.fstat(a.fileDescriptor).let { it.st_size to it.st_mtime }

    fun quedarse(a: ParcelFileDescriptor) {
        cerrarArchivo()
        archivo = a
        como = comoEs(a)
        comprobacion = null
    }

    /** Si todavía es lo que se está viendo. */
    fun sigueIgual() = archivo?.let { comoEs(it) == como } == true

    /** Lo cierra el hilo que trabaja con él, cuando termine con lo que tenga. */
    private fun cerrarArchivo() {
        archivo?.let { if (usado) Firma.HILO.execute(it::close) else it.close() }
        archivo = null
        usado = false
    }

    /** Si la firma ya trabajó con el archivo. Si no, ni siquiera se carga esa biblioteca. */
    var usado = false

    init {
        timbre?.let {
            val suena = OnFileDescriptorEventListener.EVENT_INPUT
            Looper.getMainLooper().queue.addOnFileDescriptorEventListener(it.fileDescriptor, suena) { _, _ ->
                con(Nucleo::recibir)
                suena
            }
        }
    }

    /** Hace algo con el núcleo y avisa lo que haya cambiado. */
    fun <T> con(que: (Long) -> T): T {
        val r = que(mesa)
        val cambios = Nucleo.cambios(mesa)
        if (cambios and Nucleo.ESPERA != 0) reloj.postDelayed({ con(Nucleo::esperaCumplida) }, espera)
        if (cambios and Nucleo.TODO or (cambios and Nucleo.COPIA) != 0) pantalla?.invoke(cambios)
        return r
    }

    fun estado() = Nucleo.estado(mesa).let { Estado(it[0], it[1], it[2] != 0, it[3] != 0) }

    fun texto(cual: Int) = Nucleo.texto(mesa, cual)

    fun soltar() {
        pantalla = null
        cerrarArchivo()
        reloj.removeCallbacksAndMessages(null)
        timbre?.let {
            Looper.getMainLooper().queue.removeOnFileDescriptorEventListener(it.fileDescriptor)
            it.close()
        }
        Nucleo.soltar(mesa)
        mesa = 0
    }

    class Estado(val pagina: Int, val paginas: Int, val conIndice: Boolean, val firmado: Boolean)

    companion object {
        const val CUENTA = 0
        const val AVISO = 1
        const val INDICE = 2
        const val COPIA = 3
        const val COPIA_CON_FORMATO = 4
        const val PARA_BUSCAR = 5
    }
}

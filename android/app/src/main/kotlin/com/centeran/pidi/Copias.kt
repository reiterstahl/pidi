package com.centeran.pidi

import android.content.Context
import android.os.ParcelFileDescriptor
import android.system.ErrnoException
import android.system.Os
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.ByteBuffer
import org.json.JSONException
import org.json.JSONObject

/** Dónde va la seña: la página, desde cero, y su esquina de arriba en puntos de esa página. */
data class Sitio(val pagina: Int, val x: Float, val y: Float, val escala: Float)

/** Lo que se está firmando: qué documento, quién, y con qué seña. */
data class Pedido(val documento: String, val quien: Quien, val diseno: Int, val sitio: Sitio)

/**
 * Las copias de una firma, en un lugar que es solo de Pidi: el original, por si hay que prepararla de nuevo; la que se
 * le dio a GAUDI, para comparar con lo que vuelve; y la firmada, hasta que la persona la guarde. Se escriben enteras o no
 * quedan.
 */
class Copias(private val contexto: Context) {
    private val carpeta = File(contexto.filesDir, "gaudi").apply { mkdirs() }
    private val original = File(carpeta, "original.pdf")
    val preparada = File(carpeta, "preparada.pdf")
    val firmada = File(carpeta, "firmada.pdf")
    private val datos = File(carpeta, "datos.json")
    private val nombre = File(carpeta, "nombre.txt")

    /** Lo que se le pidió a GAUDI y todavía no volvió. */
    fun pendiente(): Pedido? = try {
        if (!preparada.exists()) null else JSONObject(datos.readText()).run {
            val quien = Quien(getString("nombre"), getInt("tipo"), getString("numero"))
            val sitio = Sitio(
                getInt("pagina"), getDouble("x").toFloat(), getDouble("y").toFloat(), getDouble("escala").toFloat(),
            )
            Pedido(getString("documento"), quien, getInt("diseno"), sitio)
        }
    } catch (_: IOException) {
        null
    } catch (_: JSONException) {
        null
    }

    fun guardarOriginal(de: ParcelFileDescriptor) = escribir(original) { a -> copiar(de, a) }

    fun abrirOriginal(): ParcelFileDescriptor = leer(original)

    /** Prepara la copia para GAUDI y recién entonces reemplaza a la anterior. */
    fun preparar(sesion: Long, p: Pedido) {
        escribir(preparada) { a ->
            val s = p.sitio
            leerRespuesta(
                Firma.preparar(
                    sesion, p.quien.nombre, p.quien.tipo, p.quien.numero, p.diseno, s.pagina, s.x, s.y, s.escala, a.fd,
                ),
            )
        }
        anotar(p)
    }

    internal fun anotar(p: Pedido) {
        val j = JSONObject().put("documento", p.documento)
            .put("nombre", p.quien.nombre).put("tipo", p.quien.tipo).put("numero", p.quien.numero)
            .put("diseno", p.diseno).put("pagina", p.sitio.pagina)
            .put("x", p.sitio.x.toDouble()).put("y", p.sitio.y.toDouble()).put("escala", p.sitio.escala.toDouble())
        datos.writeText(j.toString())
    }

    /** Lo que llegó está bien: queda como la firmada, y ya no se espera nada. */
    fun recibir(llego: ParcelFileDescriptor, documento: String) {
        escribir(firmada) { a -> copiar(llego, a) }
        nombre.writeText(firmado(documento))
        descartar()
    }

    fun nombreDeLaFirmada() = try {
        nombre.readText()
    } catch (_: IOException) {
        firmado("PDF")
    }

    /** Se olvida lo que se le pidió a GAUDI. La firmada queda. */
    fun descartar() {
        for (f in listOf(preparada, datos, original)) f.delete()
    }

    /** Lo que quedó de otras veces: un día para lo pendiente, una semana para lo firmado. */
    fun limpiar() {
        val ahora = System.currentTimeMillis()
        if (preparada.exists() && ahora - preparada.lastModified() > DIA) descartar()
        if (firmada.exists() && ahora - firmada.lastModified() > 7 * DIA) firmada.delete()
    }

    fun leer(f: File): ParcelFileDescriptor = ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_ONLY)

    private fun escribir(f: File, que: (ParcelFileDescriptor) -> Unit) {
        val parte = File(carpeta, "${f.name}.parte")
        try {
            val como = ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE or
                ParcelFileDescriptor.MODE_READ_WRITE
            ParcelFileDescriptor.open(parte, como).use(que)
            if (!parte.renameTo(f)) throw IOException("no se pudo dejar ${f.name}")
        } finally {
            parte.delete()
        }
    }

    companion object {
        private const val DIA = 24 * 3600 * 1000L

        /** `Contrato.pdf` pasa a ser `Contrato-firmado.pdf`. */
        fun firmado(documento: String): String {
            val base = if (documento.endsWith(".pdf", true)) documento.dropLast(4) else documento
            return if (base.endsWith("-firmado")) "$base.pdf" else "$base-firmado.pdf"
        }

        /** Sin mover la posición: es la misma que usa el lector. */
        fun copiar(de: ParcelFileDescriptor, a: ParcelFileDescriptor) {
            val b = ByteBuffer.allocate(1 shl 16)
            val salida = FileOutputStream(a.fileDescriptor)
            var donde = 0L
            try {
                while (true) {
                    b.clear()
                    val n = Os.pread(de.fileDescriptor, b, donde)
                    if (n <= 0) break
                    salida.write(b.array(), 0, n)
                    donde += n
                }
                Os.fsync(a.fileDescriptor)
            } catch (e: ErrnoException) {
                throw IOException(e)
            }
        }
    }
}

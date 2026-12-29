package com.centeran.pidi

import android.content.Context
import android.os.ParcelFileDescriptor
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * Firmar con GAUDI y comprobar firmas. Está en otra biblioteca, con el motor de eSign: se carga recién cuando hace
 * falta, así que leer un documento cuesta lo mismo que antes. Lo que hace cada función está en
 * `complementos/firma-movil/src/puerta.rs`.
 */
object Firma {
    /** Todo lo que tarda, de a uno: así una sesión no se cierra mientras se la usa. */
    val HILO: ExecutorService = Executors.newSingleThreadExecutor()

    init {
        System.loadLibrary("pidi_firma_movil")
    }

    @JvmStatic external fun abrir(archivo: Int): String
    @JvmStatic external fun cerrar(sesion: Long)
    @JvmStatic external fun medidas(sesion: Long): FloatArray
    @JvmStatic external fun sena(sesion: Long, nombre: String, tipo: Int, numero: String, diseno: Int, salida: Int): String
    @JvmStatic external fun preparar(
        sesion: Long, nombre: String, tipo: Int, numero: String, diseno: Int, pagina: Int, x: Float, y: Float,
        escala: Float, salida: Int,
    ): String
    @JvmStatic external fun revisar(preparado: Int, llego: Int, nombre: String, tipo: Int, numero: String): String
    @JvmStatic external fun comprobar(archivo: Int): String
    @JvmStatic external fun forma(tipo: Int, texto: String, cursor: Int): String
    @JvmStatic external fun persona(nombre: String, tipo: Int, numero: String): String
    @JvmStatic external fun disenos(ingles: Boolean): String
}

/** Por qué no se pudo. `cual` es una palabra; `detalle` dice algo más, o nada. */
class Fallo(val cual: String, val detalle: String) : Exception(cual)

/** Lo que contesta la biblioteca: los renglones que siguen a «bien», o un `Fallo`. */
fun leerRespuesta(r: String): List<String> {
    val partes = r.split('\n')
    if (partes[0] == "mal") throw Fallo(partes.getOrElse(1) { "" }, partes.getOrElse(2) { "" })
    return partes.drop(1)
}

/** Quiénes firmaron un documento, o por qué no se puede saber. */
class Comprobacion(val quienes: List<Firmo>, val fallo: Fallo?) {
    class Firmo(val nombre: String, val tipo: String, val numero: String, val hora: Long, val emisor: String)

    companion object {
        fun hacer(archivo: ParcelFileDescriptor) = try {
            Comprobacion(leerRespuesta(Firma.comprobar(archivo.fd)).map {
                val (nombre, tipo, numero, hora, emisor) = it.split('\t')
                Firmo(nombre, tipo, numero, hora.toLong(), emisor)
            }, null)
        } catch (f: Fallo) {
            Comprobacion(emptyList(), f)
        }
    }
}

/** Quien firma. Queda solo en este teléfono, en un lugar que es de Pidi. */
data class Quien(val nombre: String, val tipo: Int, val numero: String) {
    fun guardar(c: Context) = prefs(c).edit()
        .putString(NOMBRE, nombre).putInt(TIPO, tipo).putString(NUMERO, numero).apply()

    companion object {
        private const val NOMBRE = "nombre"
        private const val TIPO = "tipo"
        private const val NUMERO = "numero"
        val TIPOS = listOf(R.string.cedula, R.string.dimex, R.string.didi)

        fun guardado(c: Context): Quien? {
            val p = prefs(c)
            val nombre = p.getString(NOMBRE, null) ?: return null
            return Quien(nombre, p.getInt(TIPO, 0), p.getString(NUMERO, null) ?: return null)
        }

        fun borrar(c: Context) = prefs(c).edit().remove(NOMBRE).remove(TIPO).remove(NUMERO).apply()
    }
}

private const val DISENO = "diseno"

private fun prefs(c: Context) = c.getSharedPreferences("firma", Context.MODE_PRIVATE)

/** El diseño que se usó la última vez, por su nombre: el número podría cambiar en otra versión. */
fun disenoGuardado(c: Context): String? = prefs(c).getString(DISENO, null)

fun guardarDiseno(c: Context, cual: String) = prefs(c).edit().putString(DISENO, cual).apply()

/** Cómo se explica cada problema al preparar o recibir una copia. */
fun explicar(f: Fallo): Int = when (f.cual) {
    "lee" -> R.string.fallo_lee
    "cambio" -> R.string.fallo_cambio
    "clave" -> R.string.fallo_clave
    "permite" -> R.string.fallo_permite
    "firmado" -> R.string.fallo_firmado
    "grande" -> R.string.fallo_grande
    "raro" -> R.string.fallo_raro
    "cambiada" -> R.string.fallo_cambiada
    "novale", "alterada" -> R.string.fallo_novale
    "anulado" -> R.string.fallo_anulado
    else -> R.string.fallo_otro
}

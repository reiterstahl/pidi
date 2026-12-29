package com.centeran.pidi

import android.graphics.Bitmap

/** El núcleo de Pidi, escrito en Rust. Lo que hace cada una está en `crates/android/src/puerta.rs`. */
object Nucleo {
    const val HOJAS = 1
    const val ESTADO = 1 shl 1
    const val AVISO = 1 shl 2
    const val CUENTA = 1 shl 3
    const val ESPERA = 1 shl 4
    const val INDICE = 1 shl 5
    const val COPIA = 1 shl 6
    const val TODO = HOJAS or ESTADO or AVISO or CUENTA or INDICE

    init {
        System.loadLibrary("pidi")
    }

    @JvmStatic external fun crear(pdfium: String, ingles: Boolean, ancho: Int, alto: Int, ppp: Int): Long
    @JvmStatic external fun soltar(mesa: Long)
    @JvmStatic external fun timbre(mesa: Long): Int
    @JvmStatic external fun recibir(mesa: Long)
    @JvmStatic external fun cambios(mesa: Long): Int
    @JvmStatic external fun esperaCumplida(mesa: Long)
    @JvmStatic external fun medir(mesa: Long, ancho: Int, alto: Int, ppp: Int)
    @JvmStatic external fun texto(mesa: Long, cual: Int): String
    @JvmStatic external fun estado(mesa: Long): IntArray

    @JvmStatic external fun abrir(mesa: Long, nombre: String, archivo: Int)
    @JvmStatic external fun entrar(mesa: Long, clave: String)
    @JvmStatic external fun bienvenida(mesa: Long)

    @JvmStatic external fun pintar(mesa: Long): IntArray
    @JvmStatic external fun copiarResalte(mesa: Long, cual: Int, destino: Bitmap): Boolean
    @JvmStatic external fun tomarLamina(mesa: Long, pagina: Int): Long
    @JvmStatic external fun copiarLamina(lamina: Long, destino: Bitmap): Boolean
    @JvmStatic external fun logo(destino: Bitmap, escala: Float, segundos: Float, oscuro: Boolean, fondo: Int): Boolean

    @JvmStatic external fun mover(mesa: Long, dx: Int, dy: Int): Boolean
    @JvmStatic external fun acercar(mesa: Long, k: Float, x: Float, y: Float)
    @JvmStatic external fun aLoAncho(mesa: Long, y: Float): Float
    @JvmStatic external fun frenar(mesa: Long)
    @JvmStatic external fun avanzar(mesa: Long): Boolean
    @JvmStatic external fun saltar(mesa: Long, pagina: Int)
    @JvmStatic external fun pantalla(mesa: Long, abajo: Boolean)
    @JvmStatic external fun irAlMarcador(mesa: Long, cual: Int)
    @JvmStatic external fun tocar(mesa: Long, x: Int, y: Int): String?

    @JvmStatic external fun elegirPalabra(mesa: Long, x: Int, y: Int): Boolean
    @JvmStatic external fun perseguir(mesa: Long, x: Int, y: Int): Boolean
    @JvmStatic external fun haySeleccion(mesa: Long): Boolean
    @JvmStatic external fun soltarSeleccion(mesa: Long): Boolean
    @JvmStatic external fun elegirTodo(mesa: Long)
    @JvmStatic external fun copiar(mesa: Long): Boolean

    @JvmStatic external fun buscar(mesa: Long, que: String)
    @JvmStatic external fun dejarDeBuscar(mesa: Long)
    @JvmStatic external fun otroHallazgo(mesa: Long, adelante: Boolean)
}

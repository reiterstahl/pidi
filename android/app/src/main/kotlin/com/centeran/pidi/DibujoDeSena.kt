package com.centeran.pidi

import android.content.Context
import android.graphics.Bitmap
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import java.io.File
import java.nio.ByteBuffer

/**
 * La seña como imagen, con lo que no tapa transparente: `escala` píxeles por punto. La dibuja el PDFium que trae Android,
 * porque el de Pidi atiende una cosa por vez y está con el documento.
 */
fun dibujarSena(c: Context, sesion: Long, q: Quien, diseno: Int, escala: Int): Bitmap {
    // Lleva los datos de quien firma: pierde el nombre antes de tener nada, y así no queda en el teléfono.
    val sitio = File.createTempFile("pidi", null, c.cacheDir)
    val pdf = try {
        ParcelFileDescriptor.open(sitio, ParcelFileDescriptor.MODE_READ_WRITE)
    } finally {
        sitio.delete()
    }
    try {
        leerRespuesta(Firma.sena(sesion, q.nombre, q.tipo, q.numero, diseno, pdf.fd))
    } catch (f: Fallo) {
        pdf.close()
        throw f
    }
    return PdfRenderer(pdf).use { r ->
        r.openPage(0).use { p ->
            fun sobre(color: Int): ByteBuffer {
                val m = Bitmap.createBitmap(p.width * escala, p.height * escala, Bitmap.Config.ARGB_8888)
                m.eraseColor(color)
                p.render(m, null, null, PdfRenderer.Page.RENDER_MODE_FOR_PRINT)
                return ByteBuffer.allocate(m.byteCount).also(m::copyPixelsToBuffer)
            }
            // Donde no tapa, una sale blanca y la otra negra. Sobre negro, además, los colores ya quedan multiplicados
            // por lo que tapan, que es como los quiere Android.
            val (blanca, negra) = sobre(-1).array() to sobre(0xFF000000.toInt()).array()
            for (i in negra.indices step 4) {
                val tapa = 255 - ((blanca[i + 1].toInt() and 255) - (negra[i + 1].toInt() and 255)).coerceIn(0, 255)
                for (n in 0..2) negra[i + n] = minOf(negra[i + n].toInt() and 255, tapa).toByte()
                negra[i + 3] = tapa.toByte()
            }
            Bitmap.createBitmap(p.width * escala, p.height * escala, Bitmap.Config.ARGB_8888).apply {
                copyPixelsFromBuffer(ByteBuffer.wrap(negra))
            }
        }
    }
}

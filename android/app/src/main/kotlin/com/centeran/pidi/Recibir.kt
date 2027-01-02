package com.centeran.pidi

import android.content.Context
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.system.ErrnoException
import android.system.Os
import android.system.OsConstants
import java.io.File
import java.io.FileOutputStream
import java.io.IOException

/** Un documento que entregó otra aplicación, listo para el núcleo. */
class Recibido(val nombre: String, val archivo: ParcelFileDescriptor)

/** Puede demorar, si está en la nube: nunca en el hilo de la pantalla. `null` si no lo entregaron. */
fun recibir(contexto: Context, de: Uri): Recibido? {
    // Con «file» alguien podría pedirle a Pidi que abra algo que es solo de Pidi.
    if (de.scheme != "content") return null
    return try {
        val archivo = contexto.contentResolver.openFileDescriptor(de, "r") ?: return null
        Recibido(nombreDe(contexto, de), if (seSalta(archivo)) archivo else guardar(contexto, archivo))
    } catch (_: IOException) {
        null
    } catch (_: RuntimeException) {
        // Lo que falle en la otra aplicación, y también que ya no dé permiso.
        null
    }
}

private fun nombreDe(contexto: Context, de: Uri): String {
    val nombre = try {
        contexto.contentResolver.query(de, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        }
    } catch (_: RuntimeException) {
        null
    }
    // Es solo para mostrarlo: una barra haría que se tome por una carpeta.
    return (nombre ?: "PDF").replace('/', ' ').ifBlank { "PDF" }
}

private fun seSalta(archivo: ParcelFileDescriptor) = try {
    Os.lseek(archivo.fileDescriptor, 0, OsConstants.SEEK_CUR)
    true
} catch (_: ErrnoException) {
    false
}

/**
 * Llega como un chorro y PDFium necesita ir y volver, así que se copia. El archivo pierde el nombre antes de recibir
 * nada: Android puede cerrar a Pidi en cualquier momento, y ni así queda en el teléfono una parte del documento.
 */
private fun guardar(contexto: Context, chorro: ParcelFileDescriptor): ParcelFileDescriptor {
    ParcelFileDescriptor.AutoCloseInputStream(chorro).use { de ->
        val sitio = File.createTempFile("pidi", null, contexto.cacheDir)
        val copia = try {
            ParcelFileDescriptor.open(sitio, ParcelFileDescriptor.MODE_READ_WRITE)
        } finally {
            sitio.delete()
        }
        try {
            // Sin cerrarla: es lo único que la mantiene viva.
            de.copyTo(FileOutputStream(copia.fileDescriptor))
            Os.lseek(copia.fileDescriptor, 0, OsConstants.SEEK_SET)
            return copia
        } catch (e: ErrnoException) {
            copia.close()
            throw IOException(e)
        } catch (e: IOException) {
            copia.close()
            throw e
        }
    }
}

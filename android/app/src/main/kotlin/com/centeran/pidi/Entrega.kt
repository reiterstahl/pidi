package com.centeran.pidi

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import java.io.File
import java.io.FileNotFoundException

/**
 * Le presta un documento a la aplicación que eligió la persona. Está cerrado: Android abre la puerta para cada entrega,
 * a una sola aplicación, y solo para leer. No hay más que dos cosas para entregar.
 */
class Entrega : ContentProvider() {
    override fun onCreate() = true

    private fun copias() = Copias(context!!)

    private fun archivo(u: Uri): File? = when (u.pathSegments.firstOrNull()) {
        PARA_GAUDI -> copias().preparada
        FIRMADA -> copias().firmada
        else -> null
    }?.takeIf(File::exists)

    private fun nombre(u: Uri) = when (u.pathSegments.firstOrNull()) {
        PARA_GAUDI -> copias().pendiente()?.documento ?: "PDF.pdf"
        else -> copias().nombreDeLaFirmada()
    }

    override fun openFile(u: Uri, modo: String): ParcelFileDescriptor {
        if (modo != "r") throw FileNotFoundException("solo se puede leer")
        return copias().leer(archivo(u) ?: throw FileNotFoundException("ya no está"))
    }

    override fun query(u: Uri, que: Array<String>?, d: String?, a: Array<String>?, o: String?): Cursor? {
        val f = archivo(u) ?: return null
        val columnas = (que ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE))
        return MatrixCursor(columnas, 1).apply {
            addRow(columnas.map {
                when (it) {
                    OpenableColumns.DISPLAY_NAME -> nombre(u)
                    OpenableColumns.SIZE -> f.length()
                    else -> null
                }
            })
        }
    }

    override fun getType(u: Uri) = "application/pdf"
    override fun insert(u: Uri, v: ContentValues?): Uri? = null
    override fun delete(u: Uri, d: String?, a: Array<String>?) = 0
    override fun update(u: Uri, v: ContentValues?, d: String?, a: Array<String>?) = 0

    companion object {
        const val AUTORIDAD = "com.centeran.pidi.entrega"
        private const val PARA_GAUDI = "para-gaudi"
        private const val FIRMADA = "firmada"

        private fun uri(que: String, nombre: String): Uri =
            Uri.Builder().scheme("content").authority(AUTORIDAD).appendPath(que).appendPath(nombre).build()

        fun paraGaudi(p: Pedido) = uri(PARA_GAUDI, p.documento)

        fun firmada(c: Context) = uri(FIRMADA, Copias(c).nombreDeLaFirmada())

        fun esLaFirmada(u: Uri?) = u?.authority == AUTORIDAD && u.pathSegments.firstOrNull() == FIRMADA
    }
}

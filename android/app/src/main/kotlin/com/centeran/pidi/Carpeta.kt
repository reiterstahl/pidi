package com.centeran.pidi

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import java.io.File

/**
 * La carpeta donde GAUDI Móvil deja lo que firma. Pidi la mira solo si la persona se lo permitió, solo para leer, y solo
 * mientras espera una copia.
 */
class Carpeta(private val contexto: Context) {
    private val archivos = contexto.contentResolver

    private fun esLaDeGaudi(u: Uri) = DocumentsContract.isTreeUri(u) &&
        DocumentsContract.getTreeDocumentId(u).substringAfterLast('/').contains("gaudi", true)

    fun permitida(): Uri? = archivos.persistedUriPermissions.find { it.isReadPermission && esLaDeGaudi(it.uri) }?.uri

    /** Android la recuerda. Si eligió otra, no: ese permiso no hace falta. */
    fun permitir(u: Uri): Boolean {
        if (!esLaDeGaudi(u)) return false
        return try {
            archivos.takePersistableUriPermission(u, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            true
        } catch (_: SecurityException) {
            false
        }
    }

    /** Lo que apareció después de darle esa copia a GAUDI, lo último primero. Firmada, siempre pesa más. */
    fun nuevas(preparada: File): List<Uri> {
        val carpeta = permitida() ?: return emptyList()
        val desde = preparada.lastModified() - UN_MINUTO
        val adentro =
            DocumentsContract.buildChildDocumentsUriUsingTree(carpeta, DocumentsContract.getTreeDocumentId(carpeta))
        val que = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_LAST_MODIFIED, Document.COLUMN_SIZE)
        return try {
            archivos.query(adentro, que, null, null, null)?.use { c ->
                generateSequence { if (c.moveToNext()) Triple(c.getString(0), c.getLong(1), c.getLong(2)) else null }
                    .filter { (_, cuando, pesa) -> cuando >= desde && pesa > preparada.length() }
                    .sortedByDescending { it.second }
                    .map { DocumentsContract.buildDocumentUriUsingTree(carpeta, it.first) }
                    .toList()
            }.orEmpty()
        } catch (_: RuntimeException) {
            // Ya no está, o ya no deja.
            emptyList()
        }
    }

    companion object {
        private const val UN_MINUTO = 60_000L
        const val NOMBRE = "GAUDIMovil Documentos Firmados"

        /** Para que la persona la encuentre ya abierta, y no tenga que buscarla. */
        fun pedirla(): Intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).putExtra(
            DocumentsContract.EXTRA_INITIAL_URI,
            DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", "primary:Documents/$NOMBRE"),
        ).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
    }
}

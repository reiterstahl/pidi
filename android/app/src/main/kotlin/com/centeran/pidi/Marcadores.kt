package com.centeran.pidi

import android.app.AlertDialog
import android.content.Context
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.LinearLayout
import android.widget.TextView

/** El índice del documento, encima de la página. */
fun mostrarMarcadores(contexto: Context, doc: Documento) {
    class Uno(val nivel: Int, val pagina: Int, val titulo: String)

    val todos = doc.texto(Documento.INDICE).lines().filter { it.isNotEmpty() }.map {
        val (nivel, pagina, titulo) = it.split(' ', limit = 3)
        Uno(nivel.toInt(), pagina.toInt(), titulo)
    }
    val lista = object : BaseAdapter() {
        override fun getCount() = todos.size
        override fun getItem(i: Int) = todos[i]
        override fun getItemId(i: Int) = i.toLong()
        override fun isEnabled(i: Int) = todos[i].pagina > 0
        override fun areAllItemsEnabled() = todos.all { it.pagina > 0 }

        override fun getView(i: Int, antes: View?, padre: ViewGroup): View {
            val fila = antes as? LinearLayout ?: LinearLayout(contexto).apply {
                gravity = Gravity.CENTER_VERTICAL
                minimumHeight = resources.dp(48)
                addView(TextView(contexto).apply {
                    maxLines = 2
                    ellipsize = TextUtils.TruncateAt.END
                    setTextColor(contexto.getColor(R.color.texto))
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
                }, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
                addView(TextView(contexto).apply {
                    setPadding(resources.dp(12), 0, 0, 0)
                    setTextColor(contexto.getColor(R.color.detalle))
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
                })
            }
            val m = todos[i]
            val r = contexto.resources
            // Con muchos niveles, el título todavía tiene que entrar.
            fila.setPadding(r.dp(24 + 16 * m.nivel.coerceAtMost(6)), r.dp(6), r.dp(24), r.dp(6))
            (fila.getChildAt(0) as TextView).text = m.titulo
            (fila.getChildAt(1) as TextView).text = if (m.pagina > 0) "${m.pagina}" else ""
            return fila
        }
    }
    val aqui = doc.estado().pagina
    AlertDialog.Builder(contexto)
        .setTitle(R.string.marcadores)
        .setAdapter(lista) { _, i -> doc.con { Nucleo.irAlMarcador(it, i) } }
        .setNegativeButton(R.string.cancelar, null)
        .show()
        .listView
        .setSelection(todos.indexOfLast { it.pagina in 1..aqui }.coerceAtLeast(0))
}

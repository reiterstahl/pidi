package com.centeran.pidi;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * Entrega los documentos de `muestras/`: `/archivo/…` entero, y `/chorro/…` como lo hacen los de la nube; `/lento/…`
 * es igual, pero se queda un segundo por la mitad. `/archivo/recibida.pdf` es lo que se le dio al GAUDI de mentira.
 * Está en Java porque corre en un proceso aparte, donde no están las bibliotecas de Kotlin.
 */
public class Muestras extends ContentProvider {
    @Override public boolean onCreate() { return true; }

    private void demorar(String nombre, OutputStream a) throws IOException {
        try (InputStream de = getContext().getAssets().open(nombre); a) {
            a.write(de.readNBytes(20_000));
            a.flush();
            SystemClock.sleep(1000);
            de.transferTo(a);
        }
    }

    private void copiar(String nombre, OutputStream a) throws IOException {
        try (InputStream de = getContext().getAssets().open(nombre); a) { de.transferTo(a); }
    }

    @Override public ParcelFileDescriptor openFile(Uri que, String modo) throws FileNotFoundException {
        String como = que.getPathSegments().get(0), nombre = que.getPath().substring(como.length() + 2);
        try {
            if (!como.equals("archivo")) {
                ParcelFileDescriptor[] punta = ParcelFileDescriptor.createPipe();
                new Thread(() -> {
                    try {
                        OutputStream a = new ParcelFileDescriptor.AutoCloseOutputStream(punta[1]);
                        if (como.equals("lento")) demorar(nombre, a); else copiar(nombre, a);
                    } catch (IOException e) {
                        // Del otro lado se ve cortado, que es lo que pasaría de verdad.
                    }
                }).start();
                return punta[0];
            }
            if (nombre.startsWith("recibida")) {
                return ParcelFileDescriptor.open(new File(getContext().getCacheDir(), nombre), ParcelFileDescriptor.MODE_READ_ONLY);
            }
            File copia = new File(getContext().getCacheDir(), que.getLastPathSegment());
            copiar(nombre, new FileOutputStream(copia));
            return ParcelFileDescriptor.open(copia, ParcelFileDescriptor.MODE_READ_ONLY);
        } catch (IOException e) {
            throw new FileNotFoundException(nombre);
        }
    }

    @Override public Cursor query(Uri que, String[] c, String s, String[] a, String o) {
        MatrixCursor r = new MatrixCursor(new String[] {OpenableColumns.DISPLAY_NAME});
        r.addRow(new Object[] {que.getLastPathSegment()});
        return r;
    }

    @Override public String getType(Uri que) { return "application/pdf"; }
    @Override public Uri insert(Uri que, ContentValues v) { return null; }
    @Override public int update(Uri que, ContentValues v, String s, String[] a) { return 0; }
    @Override public int delete(Uri que, String s, String[] a) { return 0; }
}

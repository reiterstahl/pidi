package com.centeran.pidi;

import android.app.Activity;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/** Recibe la copia como GAUDI Móvil, la guarda para que la prueba la mire y se cierra. Firmar, no firma. */
public class GaudiDeMentira extends Activity {
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        Uri u = getIntent().getParcelableExtra(Intent.EXTRA_STREAM);
        StringBuilder dice = new StringBuilder();
        try (Cursor c = getContentResolver().query(u, null, null, null, null)) {
            c.moveToFirst();
            dice.append(c.getString(0)).append('\n');
        }
        try (InputStream de = getContentResolver().openInputStream(u);
             OutputStream a = new FileOutputStream(new File(getCacheDir(), "recibida.pdf"))) {
            de.transferTo(a);
        } catch (IOException e) {
            dice.append(e);
        }
        try {
            getContentResolver().openOutputStream(u).close();
            dice.append("se puede escribir");
        } catch (IOException | RuntimeException e) {
            dice.append("solo se lee");
        }
        try (OutputStream a = new FileOutputStream(new File(getCacheDir(), "recibida.txt"))) {
            a.write(dice.toString().getBytes());
        } catch (IOException e) {
            throw new RuntimeException(e);
        }
        finish();
    }
}

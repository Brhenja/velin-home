package dev.velin.home;

import android.app.NativeActivity;
import android.content.Intent;
import android.net.Uri;
import java.io.*;
import java.nio.file.*;

/** Única parte en Java: recibir el archivo elegido requiere onActivityResult. */
public class MainActivity extends NativeActivity {
    public void pickWallpaper() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType("*/*");
        i.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {"image/jpeg", "image/png", "image/gif", "video/mp4"});
        startActivityForResult(i, 1);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        if (request != 1 || result != RESULT_OK || data == null) return;
        final Uri uri = data.getData();
        new Thread(() -> {
            try (InputStream in = getContentResolver().openInputStream(uri)) {
                File dir = getFilesDir();
                Path tmp = new File(dir, "wallpaper.tmp").toPath();
                Files.copy(in, tmp, StandardCopyOption.REPLACE_EXISTING);
                String type = String.valueOf(getContentResolver().getType(uri));
                Files.write(new File(dir, "wallpaper.type").toPath(), type.getBytes("UTF-8"));
                Files.move(tmp, new File(dir, "wallpaper").toPath(), StandardCopyOption.REPLACE_EXISTING);
                new File(dir, "wallpaper").setLastModified(System.currentTimeMillis());
            } catch (IOException e) {
                android.util.Log.e("VelinHome", "No se pudo copiar el fondo", e);
            }
        }).start();
    }
}

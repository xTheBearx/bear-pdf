// A picker result grants access to one URI. Rust sees only a private file.
package org.beardesign.pdf;

import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;

final class Documents {
    private final ContentResolver resolver;
    private final Context app;
    private final PdfWorker worker;
    private Uri opened;

    Documents(Context context, PdfWorker worker) {
        this.worker = worker;
        resolver = context.getContentResolver();
        app = context.getApplicationContext();
    }

    static Intent picker(JSONObject request) {
        Intent intent;
        if ("open".equals(request.optString("op"))) {
            intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        } else {
            intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
            String name = Transfers.copyName(request.optString("name"));
            intent.putExtra(Intent.EXTRA_TITLE, name);
        }
        return intent.addCategory(Intent.CATEGORY_OPENABLE)
                .setType("application/pdf");
    }

    private String displayName(Uri uri) {
        String[] columns = {OpenableColumns.DISPLAY_NAME};
        try (Cursor cursor = resolver.query(uri, columns, null, null, null)) {
            if (cursor != null && cursor.moveToFirst() && !cursor.isNull(0)) {
                return Transfers.copyName(cursor.getString(0));
            }
        }
        return "Document.pdf";
    }

    private String read(JSONObject request, Uri uri, File file)
            throws IOException, JSONException {
        try (InputStream in = resolver.openInputStream(uri);
                OutputStream out = new FileOutputStream(file)) {
            Transfers.copy(in, out, Transfers.IMPORT_LIMIT);
        }
        request.put("name", displayName(uri));
        String result = worker.dispatch(
                request.toString(), file.getPath());
        if (new JSONObject(result).getBoolean("ok")) {
            opened = uri;
        }
        return result;
    }

    private String save(JSONObject request, Uri uri, File file)
            throws IOException, JSONException {
        if (uri.equals(opened)) {
            throw new IOException("Choose a different destination.");
        }
        String result = worker.dispatch(
                request.toString(), file.getPath());
        if (!new JSONObject(result).getBoolean("ok")) {
            return result;
        }
        try (InputStream in = new FileInputStream(file);
                OutputStream out = resolver.openOutputStream(uri, "wt")) {
            Transfers.copy(in, out, Long.MAX_VALUE);
        }
        // Closing the stream may fail. Only acknowledge it afterwards.
        return worker.dispatch("{\"op\":\"saved\"}", "");
    }

    String transfer(JSONObject request, Uri uri)
            throws IOException, JSONException {
        if (!ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())) {
            throw new IOException("Choose a document provider.");
        }
        File dir = Files.createTempDirectory(
                app.getCacheDir().toPath(), "pdf-").toFile();
        File file = new File(dir, "copy.pdf");
        try {
            if ("open".equals(request.optString("op"))) {
                return read(request, uri, file);
            }
            return save(request, uri, file);
        } finally {
            file.delete();
            dir.delete();
        }
    }
}

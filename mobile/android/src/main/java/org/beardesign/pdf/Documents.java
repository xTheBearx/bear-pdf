// Stage a picker result or a shared PDF. Rust sees only a private file.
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

final class Documents {
    private final ContentResolver resolver;
    private final Context app;
    private final PdfWorker worker;
    private Uri opened;
    private volatile ProviderIO provider;

    Documents(Context context, PdfWorker worker) {
        this.worker = worker;
        resolver = context.getContentResolver();
        app = context.getApplicationContext();
    }

    void cancel() {
        ProviderIO current = provider;
        if (current != null) current.cancel();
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

    private long declaredSize(Uri uri) {
        String[] columns = {OpenableColumns.SIZE};
        try (Cursor cursor = resolver.query(uri, columns, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                int index = cursor.getColumnIndex(OpenableColumns.SIZE);
                if (index >= 0 && !cursor.isNull(index)) {
                    return cursor.getLong(index);
                }
            }
        } catch (IllegalArgumentException | UnsupportedOperationException ignored) {
            // Streaming providers need not expose a size.
        }
        return -1;
    }

    private String displayName(Uri uri) {
        String[] columns = {OpenableColumns.DISPLAY_NAME};
        try (Cursor cursor = resolver.query(uri, columns, null, null, null)) {
            if (cursor != null && cursor.moveToFirst() && !cursor.isNull(0)) {
                return Transfers.copyName(cursor.getString(0));
            }
        } catch (IllegalArgumentException | UnsupportedOperationException ignored) {
            // Stream-only providers need not implement metadata queries.
        }
        return "Document.pdf";
    }

    private String read(JSONObject request, Uri uri, File file)
            throws IOException, JSONException {
        String name = provider.await(guard -> {
            long expected = declaredSize(uri);
            if (expected > Transfers.IMPORT_LIMIT) throw new Transfers.TooLarge();
            guard.check();
            try (InputStream in = resolver.openInputStream(uri);
                    OutputStream out = new FileOutputStream(file)) {
                Transfers.copy(in, out, Transfers.IMPORT_LIMIT, guard);
            }
            guard.check();
            Transfers.verifyImport(expected, file.length());
            return displayName(uri);
        });
        request.put("name", name);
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
        // Only this serial caller can acknowledge a completed, timely save.
        // Even if a provider returns late from close it cannot touch Rust.
        provider.await(guard -> {
            try (InputStream in = new FileInputStream(file);
                    OutputStream out = resolver.openOutputStream(uri, "wt")) {
                Transfers.copy(in, out, Long.MAX_VALUE, guard);
            }
            return null;
        });
        return worker.dispatch("{\"op\":\"saved\"}", "");
    }

    String transfer(JSONObject request, Uri uri)
            throws IOException, JSONException {
        if (!ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())) {
            throw new IOException("Choose a document provider.");
        }
        // Never reuse a cancelled guard. A stalled provider may be reading it.
        provider = new ProviderIO();
        try (PrivateCache stage = new PrivateCache(app.getCacheDir())) {
            if ("open".equals(request.optString("op"))) {
                return read(request, uri, stage.copy);
            }
            return save(request, uri, stage.copy);
        }
    }
}

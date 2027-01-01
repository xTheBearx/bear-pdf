// On-device exercise of real Android document streams and the :pdf worker.
package org.beardesign.pdf;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.provider.MediaStore;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.Locale;

import static java.nio.charset.StandardCharsets.US_ASCII;

public final class DeviceChecks extends Instrumentation {
    private static final String OPEN = "{\"op\":\"open\"}";
    private static final String SAVE = "{\"op\":\"save\"}";
    private static final String FRAME =
            "{\"op\":\"render\",\"page\":0,\"width\":320}";
    private ContentResolver resolver;

    @Override
    public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        start();
    }

    @Override
    public void onStart() {
        Bundle results = new Bundle();
        try {
            Context target = getTargetContext();
            resolver = target.getContentResolver();
            intents(target);
            documents(target);
            results.putString("bear", "passed");
            finish(Activity.RESULT_OK, results);
        } catch (Exception | AssertionError e) {
            results.putString("bear", "failed " + e.getClass().getSimpleName());
            results.putString("step", e.getStackTrace()[0].toString());
            finish(Activity.RESULT_CANCELED, results);
        }
    }

    private static void check(boolean ok) {
        if (!ok) throw new AssertionError();
    }

    private static void intents(Context target) throws Exception {
        Intent picker = Documents.picker(new JSONObject(OPEN));
        check(Intent.ACTION_OPEN_DOCUMENT.equals(picker.getAction()));
        check("application/pdf".equals(picker.getType()));
        check(picker.hasCategory(Intent.CATEGORY_OPENABLE));
        Intent save = Documents.picker(new JSONObject(SAVE));
        check(Intent.ACTION_CREATE_DOCUMENT.equals(save.getAction()));
        Uri privatePath = Uri.fromFile(new File(target.getCacheDir(), "copy.pdf"));
        Intent view = new Intent(Intent.ACTION_VIEW)
                .setDataAndType(privatePath, "application/pdf");
        check(ExternalPdf.granted(target, view) == null);
        Intent share = new Intent(Intent.ACTION_SEND).setType("application/pdf")
                .putExtra(Intent.EXTRA_STREAM, privatePath);
        check(ExternalPdf.granted(target, share) == null);
        Uri content = Uri.parse("content://example.invalid/document/1");
        view.setDataAndType(content, "application/pdf");
        check(content.equals(ExternalPdf.requested(view)));
        share.putExtra(Intent.EXTRA_STREAM, content);
        check(content.equals(ExternalPdf.requested(share)));
        share.removeExtra(Intent.EXTRA_STREAM);
        ClipData clip = ClipData.newRawUri("PDF", content);
        share.setClipData(clip);
        check(content.equals(ExternalPdf.requested(share)));
        clip.addItem(new ClipData.Item(content));
        check(ExternalPdf.requested(share) == null);
        view.setDataAndType(content, "text/html");
        check(ExternalPdf.requested(view) == null);
    }

    private Uri temporary(String name) throws IOException {
        ContentValues values = new ContentValues();
        values.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
        values.put(MediaStore.MediaColumns.MIME_TYPE, "application/pdf");
        values.put(MediaStore.MediaColumns.IS_PENDING, 1);
        Uri result = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
        if (result == null) throw new IOException("Cannot stage test file");
        return result;
    }

    private static JSONObject success(String reply) throws Exception {
        JSONObject value = new JSONObject(reply);
        check(value.getBoolean("ok"));
        return value;
    }

    private void documents(Context target) throws Exception {
        File directory = Files.createTempDirectory(target.getNoBackupFilesDir()
                .toPath(), "device-test-").toFile();
        PdfWorker worker = new PdfWorker(target, source -> {});
        Uri input = null;
        Uri output = null;
        try {
            input = temporary("Bear PDF test.pdf");
            output = temporary("Bear PDF copy.pdf");
            byte[] original = sample();
            try (OutputStream out = resolver.openOutputStream(input, "wt")) {
                out.write(original);
            }
            success(worker.dispatch("{\"op\":\"start\"}", directory.getPath()));
            roundTrip(new Documents(target, worker), worker, input, output, directory);
            try (InputStream in = resolver.openInputStream(input)) {
                ByteArrayOutputStream bytes = new ByteArrayOutputStream();
                Transfers.copy(in, bytes, original.length);
                check(Arrays.equals(original, bytes.toByteArray()));
            }
        } finally {
            worker.stop();
            if (input != null) resolver.delete(input, null, null);
            if (output != null) resolver.delete(output, null, null);
            new File(directory, "recovery.pdf").delete();
            directory.delete();
        }
    }

    private void roundTrip(Documents files, PdfWorker worker, Uri input,
            Uri output, File directory) throws Exception {
        File draft = new File(directory, "recovery.pdf");
        check(success(files.transfer(new JSONObject(OPEN), input)).getInt("pages") == 1);
        JSONObject before = success(worker.dispatch(FRAME, ""));
        check(before.getDouble("height") > before.getDouble("width"));
        String rotate = "{\"op\":\"rotate\",\"turns\":1}";
        check(success(worker.dispatch(rotate, "")).getBoolean("dirty"));
        check(draft.isFile());
        check(!new JSONObject(files.transfer(new JSONObject(OPEN), input)).getBoolean("ok"));
        failedSave(files, input, draft);
        Uri revoked = temporary("Bear PDF test missing.pdf");
        resolver.delete(revoked, null, null);
        failedSave(files, revoked, draft);
        check(success(worker.dispatch("{\"op\":\"state\"}", "")).getBoolean("dirty"));
        check(!success(files.transfer(new JSONObject(SAVE), output)).getBoolean("dirty"));
        check(!draft.exists());
        success(files.transfer(new JSONObject(OPEN), output));
        JSONObject after = success(worker.dispatch(FRAME, ""));
        check(after.getDouble("height") < after.getDouble("width"));
        success(worker.dispatch("{\"op\":\"close\"}", ""));
    }

    private static void failedSave(Documents files, Uri uri, File draft)
            throws Exception {
        try {
            files.transfer(new JSONObject(SAVE), uri);
            throw new AssertionError("Unexpected save");
        } catch (IOException | SecurityException expected) {
            check(draft.isFile());
        }
    }

    private static byte[] sample() {
        String[] objects = {
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 240 320] "
                + "/Resources << >> /Contents 4 0 R >>",
            "<< /Length 4 >>\nstream\nq Q\nendstream"
        };
        StringBuilder text = new StringBuilder("%PDF-1.4\n");
        StringBuilder offsets = new StringBuilder("xref\n0 5\n0000000000 65535 f \n");
        for (int i = 0; i < objects.length; ++i) {
            offsets.append(String.format(Locale.ROOT, "%010d 00000 n \n", text.length()));
            text.append(i + 1).append(" 0 obj\n").append(objects[i]).append("\nendobj\n");
        }
        int start = text.length();
        return text.append(offsets).append("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n")
                .append(start).append("\n%%EOF\n").toString().getBytes(US_ASCII);
    }
}

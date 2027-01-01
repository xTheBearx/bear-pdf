// Accept a single temporary Android PDF grant. Never forward a URI to JS.
package org.beardesign.pdf;

import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.Process;
import android.widget.Toast;

final class ExternalPdf {
    private ExternalPdf() {}

    @SuppressWarnings("deprecation")
    private static Uri stream(Intent intent) {
        ClipData data = intent.getClipData();
        if (data != null && data.getItemCount() != 1) return null;
        if (!intent.hasExtra(Intent.EXTRA_STREAM)) {
            return data == null ? null : data.getItemAt(0).getUri();
        }
        if (Build.VERSION.SDK_INT >= 33) {
            return intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class);
        }
        return intent.getParcelableExtra(Intent.EXTRA_STREAM);
    }

    static Uri requested(Intent intent) {
        if (!"application/pdf".equalsIgnoreCase(intent.getType())) return null;
        Uri uri;
        if (Intent.ACTION_VIEW.equals(intent.getAction())) {
            uri = intent.getData();
        } else if (Intent.ACTION_SEND.equals(intent.getAction())) {
            uri = stream(intent);
        } else {
            return null;
        }
        if (uri == null || !ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())
                || uri.getAuthority() == null || uri.getAuthority().isEmpty()) {
            return null;
        }
        return uri;
    }

    static Uri granted(Context context, Intent intent) {
        Uri uri = requested(intent);
        if (uri == null) return null;
        int status = context.checkUriPermission(uri, Process.myPid(),
                Process.myUid(), Intent.FLAG_GRANT_READ_URI_PERMISSION);
        return status == PackageManager.PERMISSION_GRANTED ? uri : null;
    }

    static boolean offer(Context context, Intent intent, PendingOpen<Uri> open) {
        if (intent == null || (intent.getFlags()
                & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return false;
        String action = intent.getAction();
        if (!Intent.ACTION_VIEW.equals(action)
                && !Intent.ACTION_SEND.equals(action)) return false;
        try {
            Uri uri = granted(context, intent);
            if (uri != null) {
                open.offer(uri);
                return true;
            }
        } catch (RuntimeException ignored) {
            // A malformed sender parcel should not interrupt the active file.
        }
        Toast.makeText(context, "Cannot access this PDF. Try Open PDF.",
                Toast.LENGTH_LONG).show();
        return false;
    }
}

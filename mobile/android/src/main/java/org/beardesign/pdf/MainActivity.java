// Android owns insets, Back and document pickers. The Rust worker owns the PDF.
package org.beardesign.pdf;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.webkit.JavascriptInterface;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.widget.FrameLayout;
import android.window.OnBackInvokedDispatcher;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public final class MainActivity extends Activity {
    private static final int DOCUMENT = 1;
    private static final String CANCEL = "{\"ok\":false,\"cancelled\":true}";
    private static final String FAILURE =
            "{\"ok\":false,\"error\":\"Could not complete that action."
                    + " Please try again.\"}";
    private static final String TOO_LARGE =
            "{\"ok\":false,\"error\":\"Choose a PDF of 32 MiB or less.\"}";
    // Recreated activities must wait for any in-flight writes.
    private static final ExecutorService WORKER =
            Executors.newSingleThreadExecutor();
    private WebView web;
    private Documents documents;
    private JSONObject pending;
    private boolean started;
    private boolean ready;
    private float keyboard;

    static {
        System.loadLibrary("bear_pdf_mobile");
    }

    static native String dispatch(String request, String path);

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        documents = new Documents(this);
        web = new WebView(this);
        WebSettings settings = web.getSettings();
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setBlockNetworkLoads(true);
        settings.setTextZoom(100);
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        web.setSaveEnabled(false);
        web.setWebViewClient(new LocalAssets(
                getAssets(), this::pageReady, this::replaceRenderer));
        web.addJavascriptInterface(new Bridge(), "BearAndroid");
        fitWindow();
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::goBack);
        }
        web.loadUrl(LocalAssets.INDEX);
    }

    @SuppressWarnings("deprecation")
    private void fitWindow() {
        if (Build.VERSION.SDK_INT < 35) {
            getWindow().setDecorFitsSystemWindows(false);
        }
        FrameLayout frame = new FrameLayout(this);
        frame.addView(web);
        frame.setOnApplyWindowInsetsListener((view, window) -> {
            Insets safe = window.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout()
                    | WindowInsets.Type.mandatorySystemGestures());
            int ime = window.getInsets(WindowInsets.Type.ime()).bottom;
            int bottom = Math.max(safe.bottom, ime);
            view.setPadding(safe.left, safe.top, safe.right, bottom);
            float density = getResources().getDisplayMetrics().density;
            float height = (bottom - safe.bottom) / density;
            if (height != keyboard) {
                keyboard = height;
                if (ready) sendKeyboard();
            }
            return WindowInsets.CONSUMED;
        });
        setContentView(frame);
    }

    private void sendKeyboard() {
        web.evaluateJavascript("window.bearKeyboard?.(" + keyboard + ")", null);
    }

    private void pageReady() {
        if (web == null) return;
        ready = true;
        sendKeyboard();
        sendTextScale();
    }

    private void sendTextScale() {
        float scale = getResources().getConfiguration().fontScale;
        web.evaluateJavascript("window.bearTextScale?.(" + scale + ")", null);
    }

    @Override
    public void onConfigurationChanged(Configuration config) {
        super.onConfigurationChanged(config);
        if (ready) sendTextScale();
        if (web != null) web.requestApplyInsets();
    }

    private void goBack() {
        if (pending != null || web == null) return;
        web.evaluateJavascript("window.bearBack?.()", result -> {
            if ("false".equals(result) || !ready) moveTaskToBack(true);
        });
    }

    @SuppressWarnings("deprecation")
    @Override
    public void onBackPressed() {
        goBack();
    }

    public final class Bridge {
        @JavascriptInterface
        public void postMessage(String message) {
            try {
                JSONObject request = new JSONObject(message);
                long id = request.getLong("id");
                runOnUiThread(() -> accept(id, request));
            } catch (JSONException ignored) {
                // An unaddressed request cannot receive a reply.
            }
        }
    }

    private void accept(long id, JSONObject request) {
        if (isDestroyed() || web == null) return;
        String op = request.optString("op");
        if (pending != null || request.has("path")
                || !Transfers.allowed(op, started)) {
            reply(id, FAILURE, false);
            return;
        }
        if ("open".equals(op) || "save".equals(op)) {
            pending = request;
            try {
                startActivityForResult(Documents.picker(request), DOCUMENT);
            } catch (ActivityNotFoundException | SecurityException e) {
                reply(id, FAILURE, true);
            }
            return;
        }
        started = true;
        WORKER.execute(() -> {
            try {
                String path = "start".equals(op)
                        ? getNoBackupFilesDir().getPath() : "";
                reply(id, dispatch(request.toString(), path), false);
            } catch (RuntimeException failure) {
                reply(id, FAILURE, false);
            }
        });
    }

    @Override
    protected void onActivityResult(int code, int status, Intent data) {
        super.onActivityResult(code, status, data);
        if (code != DOCUMENT || pending == null) return;
        Uri uri = data == null ? null : data.getData();
        JSONObject request = pending;
        long id = request.optLong("id");
        if (status != RESULT_OK || uri == null) {
            reply(id, CANCEL, true);
            return;
        }
        WORKER.execute(() -> {
            try {
                reply(id, documents.transfer(request, uri), true);
            } catch (Transfers.TooLarge e) {
                reply(id, TOO_LARGE, true);
            } catch (IOException | JSONException | RuntimeException e) {
                reply(id, FAILURE, true);
            }
        });
    }

    private void reply(long id, String result, boolean endPicker) {
        String call = "window.bearReceive(" + id + ",JSON.parse("
                + JSONObject.quote(result == null ? FAILURE : result) + "))";
        runOnUiThread(() -> {
            if (isDestroyed() || web == null) return;
            if (endPicker) pending = null;
            web.evaluateJavascript(call, null);
        });
    }

    private void releaseView() {
        ready = false;
        if (web.getParent() instanceof ViewGroup) {
            ((ViewGroup) web.getParent()).removeView(web);
        }
        web.destroy();
        web = null;
    }

    private void replaceRenderer() {
        releaseView();
        recreate();
    }

    @Override
    protected void onDestroy() {
        if (web != null) releaseView();
        super.onDestroy();
    }
}

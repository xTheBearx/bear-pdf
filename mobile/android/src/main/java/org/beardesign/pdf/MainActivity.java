// Android owns insets, Back and document pickers. The Rust worker owns the PDF.
package org.beardesign.pdf;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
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
    private static final String CANCEL = "{\"ok\":false,\"cancelled\":true}";
    private static final String FAILURE =
            "{\"ok\":false,\"error\":\"Could not complete that action."
                    + " Please try again.\"}";
    private static final String CANCELLED_SAVE =
            "{\"ok\":false,\"error\":\"Save stopped. Check the destination"
                    + " for a partial copy.\"}";
    private static final String PROVIDER_BUSY =
            "{\"ok\":false,\"error\":\"The provider is taking too long."
                    + " Check any partial copy and try a local folder.\"}";
    private static final String TOO_LARGE =
            "{\"ok\":false,\"error\":\"Choose a PDF of 32 MiB or less.\"}";
    // Recreated activities must wait for any in-flight writes.
    private static final ExecutorService WORKER =
            Executors.newSingleThreadExecutor();
    private final PendingOpen<Uri> incoming = new PendingOpen<>();
    private WebView web;
    private FrameLayout frame;
    private Documents documents;
    private JSONObject pending;
    private PdfWorker worker;
    private int nextPicker;
    private int pickerId;
    private long activeId;
    private boolean ready;
    private float keyboard;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        // Run after all prior transfers, before this reader can start one.
        WORKER.execute(() -> PrivateCache.clean(getCacheDir()));
        if (state == null) ExternalPdf.offer(this, getIntent(), incoming);
        web = new WebView(this);
        WebSettings settings = web.getSettings();
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setBlockNetworkLoads(true);
        settings.setTextZoom(100);
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        web.setSaveEnabled(false);
        web.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        web.setImportantForContentCapture(
                View.IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS);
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
            getWindow().setStatusBarColor(Color.TRANSPARENT);
            getWindow().setNavigationBarColor(Color.TRANSPARENT);
        }
        frame = new FrameLayout(this);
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
        offerIncoming();
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (ExternalPdf.offer(this, intent, incoming)) offerIncoming();
    }

    private void offerIncoming() {
        String token = incoming.token();
        if (ready && web != null && token != null) {
            web.evaluateJavascript("window.bearIncoming?.("
                    + JSONObject.quote(token) + ")", null);
        }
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

    private void trimPageCache() {
        if (ready && web != null) {
            web.evaluateJavascript("window.bearMemoryPressure?.()", null);
        }
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        trimPageCache();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onLowMemory() {
        super.onLowMemory();
        trimPageCache();
    }

    private void goBack() {
        if (web == null) return;
        if (pending != null) {
            if (documents != null) documents.cancel();
            return;
        }
        web.evaluateJavascript("window.bearBack?.()", result -> {
            if ("false".equals(result) || !ready) moveTaskToBack(true);
        });
    }

    @SuppressWarnings("deprecation")
    @Override
    public void onBackPressed() {
        goBack();
    }

    private void updateChrome(boolean dark, int background) {
        if (web == null || isDestroyed()) return;
        frame.setBackgroundColor(background);
        WindowInsetsController bars = getWindow().getInsetsController();
        if (bars == null) return;
        int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        bars.setSystemBarsAppearance(dark ? 0 : mask, mask);
    }

    public final class Bridge {
        @JavascriptInterface
        public void setChrome(boolean dark, String color) {
            if (color == null || !color.matches("#[0-9A-Fa-f]{6}")) return;
            runOnUiThread(() -> updateChrome(dark, Color.parseColor(color)));
        }

        @JavascriptInterface
        public void postMessage(String message) {
            if (!Exchange.admissible(message)) return;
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
        if ("decline".equals(op) && !request.has("path")) {
            Uri uri = incoming.take(request.optString("incoming"));
            deliver(id, uri == null ? CANCEL : "{\"ok\":true}");
            return;
        }
        if (activeId != 0 || pending != null || request.has("path")
                || !Transfers.allowed(op, worker != null)) {
            deliver(id, FAILURE);
            return;
        }
        if ("start".equals(op)) {
            worker = new PdfWorker(this, this::lost);
            documents = new Documents(this, worker);
        }
        activeId = id;
        if ("open".equals(op) && request.has("incoming")) {
            Uri uri = incoming.take(request.optString("incoming"));
            request.remove("incoming");
            pending = request;
            transfer(uri);
            return;
        }
        if ("open".equals(op) || "save".equals(op)) {
            pending = request;
            nextPicker = nextPicker % 65535 + 1;
            pickerId = nextPicker;
            try {
                startActivityForResult(Documents.picker(request), pickerId);
            } catch (ActivityNotFoundException | SecurityException e) {
                pickerId = 0;
                pending = null;
                activeId = 0;
                deliver(id, FAILURE);
            }
            return;
        }
        PdfWorker source = worker;
        WORKER.execute(() -> dispatch(source, id, request));
    }

    private void dispatch(PdfWorker source, long id, JSONObject request) {
        try {
            boolean start = "start".equals(request.optString("op"));
            String path = start ? getNoBackupFilesDir().getPath() : "";
            String result = source.dispatch(request.toString(), path);
            if (start && !new JSONObject(result).getBoolean("ok")) {
                source.fail();
                return;
            }
            reply(source, id, result, false);
        } catch (RuntimeException | JSONException e) {
            source.fail();
        }
    }

    private void lost(PdfWorker source) {
        runOnUiThread(() -> {
            if (source != worker || web == null || isDestroyed()) return;
            worker = null;
            pickerId = 0;
            pending = null;
            documents = null;
            // A success already sent to the WebView is now an idle loss.
            deliver(activeId, PdfWorker.LOST);
            activeId = 0;
        });
    }

    @Override
    protected void onActivityResult(int code, int status, Intent data) {
        super.onActivityResult(code, status, data);
        if (pickerId == 0 || code != pickerId || pending == null) return;
        pickerId = 0;
        transfer(status == RESULT_OK && data != null ? data.getData() : null);
    }

    private void transfer(Uri uri) {
        JSONObject request = pending;
        long id = request.optLong("id");
        if (uri == null) {
            pending = null;
            activeId = 0;
            deliver(id, CANCEL);
            return;
        }
        PdfWorker source = worker;
        Documents files = documents;
        WORKER.execute(() -> {
            if (source.stopped()) return;
            try {
                reply(source, id, files.transfer(request, uri), true);
            } catch (ProviderIO.Cancelled e) {
                boolean save = "save".equals(request.optString("op"));
                reply(source, id, save ? CANCELLED_SAVE : CANCEL, true);
            } catch (ProviderIO.Unavailable e) {
                reply(source, id, PROVIDER_BUSY, true);
            } catch (Transfers.TooLarge e) {
                reply(source, id, TOO_LARGE, true);
            } catch (IOException | JSONException | RuntimeException e) {
                reply(source, id, FAILURE, true);
            }
        });
    }

    private void reply(PdfWorker source, long id, String result, boolean done) {
        String call = script(id, result);
        runOnUiThread(() -> {
            if (isDestroyed() || web == null || worker != source
                    || source.stopped()) return;
            if (done) pending = null;
            if (activeId == id) activeId = 0;
            web.evaluateJavascript(call, null);
        });
    }

    private static String script(long id, String result) {
        return "window.bearReceive(" + id + ",JSON.parse("
                + JSONObject.quote(result == null ? FAILURE : result) + "))";
    }

    private void deliver(long id, String result) {
        web.evaluateJavascript(script(id, result), null);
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
        if (worker != null) WORKER.execute(worker::stop);
        worker = null;
        if (web != null) releaseView();
        super.onDestroy();
    }
}

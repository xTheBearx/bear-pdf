// The only origin in the WebView is the bundled interface.
package org.beardesign.pdf;

import android.content.res.AssetManager;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.webkit.WebViewClient;

import java.io.IOException;
import java.util.Collections;

final class LocalAssets extends WebViewClient {
    private static final String ROOT = "https://appassets.androidplatform.net/";
    static final String INDEX = ROOT + "index.html";
    private static final String POLICY = "default-src 'none'; "
            + "script-src 'self'; style-src 'self' 'unsafe-inline'; "
            + "img-src 'self' data:; font-src 'self'; base-uri 'none'; "
            + "frame-ancestors 'none'; form-action 'none'";
    private final AssetManager assets;
    private final Runnable ready;
    private final Runnable replaceRenderer;

    LocalAssets(AssetManager assets, Runnable ready, Runnable replaceRenderer) {
        this.assets = assets;
        this.ready = ready;
        this.replaceRenderer = replaceRenderer;
    }

    @Override
    public boolean shouldOverrideUrlLoading(
            WebView view, WebResourceRequest request) {
        return true;
    }

    @Override
    public void onPageFinished(WebView view, String url) {
        if (INDEX.equals(url)) {
            ready.run();
        }
    }

    private static String type(String file) {
        if ("index.html".equals(file)) return "text/html";
        if (file.endsWith(".css")) return "text/css";
        if (file.endsWith(".js")) return "text/javascript";
        if (file.endsWith(".png")) return "image/png";
        if (file.endsWith(".ttf")) return "font/ttf";
        return null;
    }

    @Override
    public WebResourceResponse shouldInterceptRequest(WebView view,
            WebResourceRequest request) {
        String url = request.getUrl().toString();
        if (url.startsWith(ROOT) && "GET".equals(request.getMethod())) {
            String file = url.substring(ROOT.length());
            if ("notices.generated.js".equals(file)
                        || file.matches("(fonts/)?[a-zA-Z0-9_-]+[.][a-z0-9]+")) {
                try {
                    String mime = type(file);
                    if (mime != null) {
                        String encoding = mime.startsWith("text/")
                                ? "UTF-8" : null;
                        return new WebResourceResponse(
                                mime, encoding, 200, "OK",
                                Collections.singletonMap(
                                        "Content-Security-Policy", POLICY),
                                assets.open(file));
                    }
                } catch (IOException ignored) {
                    // Never fall back to the network.
                }
            }
        }
        return new WebResourceResponse("text/plain", "UTF-8", null);
    }

    @Override
    public boolean onRenderProcessGone(
            WebView view, RenderProcessGoneDetail detail) {
        // Recreate the interface while the Rust session is still alive.
        replaceRenderer.run();
        return true;
    }
}

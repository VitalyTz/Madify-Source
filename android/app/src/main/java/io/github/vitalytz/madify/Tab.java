package io.github.vitalytz.madify;

import android.annotation.SuppressLint;
import android.graphics.Bitmap;
import android.net.Uri;
import android.net.http.SslError;
import android.os.Bundle;
import android.os.Message;
import android.view.MotionEvent;
import android.view.View;
import android.webkit.CookieManager;
import android.webkit.GeolocationPermissions;
import android.webkit.HttpAuthHandler;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.SslErrorHandler;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

import androidx.webkit.Profile;
import androidx.webkit.ProfileStore;
import androidx.webkit.WebViewCompat;
import androidx.webkit.WebViewFeature;

import java.io.ByteArrayInputStream;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Satu tab dan halamannya. WebView-nya baru dibuat saat ada situs yang dibuka. */
final class Tab {
    private static boolean cleaned;
    /** Profil tab privat yang sedang terbuka; baru setiap kali semua tab privat sudah ditutup. */
    private static String secret;

    final boolean priv;
    private final MainActivity main;

    String url = "", title = "";
    Bitmap icon, thumb;
    WebView web;
    private Bundle state;
    /** Home page sedang tampil. `over`: ia menutupi halaman web, jadi Kembali membukanya lagi. */
    boolean home = true, over;
    private boolean fromHome = true;
    /** Dibuka aplikasi lain: Kembali menutup tab ini dan pulang ke sana. */
    boolean external;
    boolean desktop, loading;
    int progress, blocked, group;
    /** Judul dan keterangan bila halaman gagal dibuka. */
    String[] err;
    /** Halaman yang sedang dituju, sebelum mesin web mulai menampilkannya. */
    private String going = "";
    Tab parent;
    long seen;

    Tab(MainActivity main, boolean priv) {
        this.main = main;
        this.priv = priv;
    }

    /** Tab dari sesi sebelumnya; halamannya dimuat saat dibuka. */
    void restore(String url, String title) {
        this.url = url;
        this.title = title;
        home = fromHome = false;
    }

    String label() {
        return home ? Core.tr(priv ? "Tab privat baru" : "Tab baru") : title.isEmpty() ? url : title;
    }

    // ---- navigasi ----

    void go(String u) {
        if (home && !over) {
            drop();
            fromHome = true;
        }
        home = over = false;
        err = null;
        url = going = u;
        title = "";
        icon = null;
        if (web == null) web = make();
        web.loadUrl(u);
    }

    /** Pastikan halamannya ada sebelum ditampilkan. */
    void wake() {
        if (home || web != null || err != null) return;
        web = make();
        going = url;
        if (state == null || web.restoreState(state) == null) web.loadUrl(url);
        state = null;
    }

    boolean back() {
        if (home) {
            if (!over) return false;
            home = over = false;
            return true;
        }
        if (web != null && web.canGoBack()) {
            err = null;
            web.goBack();
            return true;
        }
        if (!fromHome || parent != null || external) return false;
        home = true;
        return true;
    }

    boolean canForward() {
        return home ? !over && web != null : web != null && web.canGoForward();
    }

    void forward() {
        if (home) home = false;
        else web.goForward();
    }

    void toHome() {
        if (home) return;
        home = over = true;
    }

    void reload() {
        boolean failed = err != null;
        err = null;
        going = url;
        if (web == null) wake();
        else if (failed) web.loadUrl(url); // halaman gagal belum tentu tercatat di mesinnya
        else web.reload();
    }

    /** Lepas halaman dari memori, tapi ingat riwayat dan letak gulirannya. */
    void sleep() {
        if (web == null) return;
        Bundle b = new Bundle();
        if (web.saveState(b) != null) state = b;
        kill();
    }

    void drop() {
        state = null;
        kill();
    }

    private void kill() {
        if (web == null) return;
        WebView w = web;
        web = null;
        loading = false;
        if (w.getParent() instanceof android.view.ViewGroup g) g.removeView(w);
        w.destroy();
    }

    // ---- profil privat ----

    static boolean canHide() {
        return WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE);
    }

    static CookieManager cookies(boolean priv) {
        return priv ? ProfileStore.getInstance().getOrCreateProfile(secret).getCookieManager() : CookieManager.getInstance();
    }

    /** Tab privat terakhir ditutup. Profilnya sendiri dihapus saat Madify dibuka lagi. */
    static void burn() {
        if (secret == null) return;
        Profile p = ProfileStore.getInstance().getOrCreateProfile(secret);
        p.getCookieManager().removeAllCookies(null);
        p.getWebStorage().deleteAllData();
        p.getGeolocationPermissions().clearAll();
        secret = null;
    }

    private static void clean() {
        if (cleaned || !canHide()) return;
        cleaned = true;
        ProfileStore s = ProfileStore.getInstance();
        for (String n : s.getAllProfileNames()) if (!n.equals(Profile.DEFAULT_PROFILE_NAME)) s.deleteProfile(n);
    }

    // ---- mesin web ----

    static String agent(MainActivity main, boolean desktop) {
        String ua = WebSettings.getDefaultUserAgent(main);
        if (desktop) {
            Matcher m = Pattern.compile("Chrome/[\\d.]+").matcher(ua);
            return "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) " + (m.find() ? m.group() : "Chrome/140.0.0.0") + " Safari/537.36";
        }
        // Tanpa tanda WebView, supaya situs memperlakukannya sebagai browser biasa.
        return ua.replace("; wv", "").replace("Version/4.0 ", "");
    }

    @SuppressLint({"SetJavaScriptEnabled", "ClickableViewAccessibility"})
    WebView make() {
        clean();
        WebView w = new WebView(main);
        if (priv) {
            if (secret == null) secret = "privat" + System.currentTimeMillis();
            ProfileStore.getInstance().getOrCreateProfile(secret);
            WebViewCompat.setProfile(w, secret);
        }
        WebSettings s = w.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setBuiltInZoomControls(true);
        s.setDisplayZoomControls(false);
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(true);
        s.setSupportMultipleWindows(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE);
        s.setUserAgentString(agent(main, desktop));
        w.setBackgroundColor(Ui.page);
        if (main.set.optBoolean("adblock") && WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            WebViewCompat.addDocumentStartJavaScript(w, Core.text("adclean"), Set.of("*"));
        }
        w.setWebViewClient(new Client());
        w.setWebChromeClient(new Chrome());
        w.setDownloadListener((u, ua, disp, mime, len) -> main.download(u, ua, disp, mime, priv));
        w.setFindListener((i, n, done) -> main.found(i, n));
        w.setOnLongClickListener(v -> main.linkMenu(this));
        w.setOnTouchListener(new Hide());
        w.setOnScrollChangeListener((v, x, y, ox, oy) -> {
            if (y == 0 && oy > 0) main.bars(true);
        });
        return w;
    }

    void setDesktop(boolean on) {
        desktop = on;
        if (web == null) return;
        web.getSettings().setUserAgentString(agent(main, on));
        reload();
    }

    /** Bar disembunyikan setelah jari menggulir ke bawah, dan kembali saat menggulir ke atas. */
    private final class Hide implements View.OnTouchListener {
        private int from;

        @Override
        @SuppressLint("ClickableViewAccessibility")
        public boolean onTouch(View v, MotionEvent e) {
            if (e.getActionMasked() == MotionEvent.ACTION_DOWN) from = v.getScrollY();
            if (e.getActionMasked() == MotionEvent.ACTION_UP) {
                int d = v.getScrollY() - from;
                if (d > Ui.dp(40) && v.getScrollY() > Ui.dp(120)) main.bars(false);
                else if (d < -Ui.dp(16)) main.bars(true);
            }
            return false;
        }
    }

    private void visit() {
        if (!priv && err == null) Core.ask("visit", "url", url, "title", title.isEmpty() ? url : title);
    }

    private void fail(String head, String why) {
        err = new String[] {head, why};
        icon = null;
        loading = false;
        main.update(this);
    }

    private final class Client extends WebViewClient {
        @Override
        public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
            String scheme = String.valueOf(r.getUrl().getScheme()).toLowerCase();
            if (Set.of("http", "https", "about", "data", "blob", "javascript").contains(scheme)) {
                if (r.isForMainFrame()) going = r.getUrl().toString();
                return false;
            }
            if (r.isForMainFrame() && (r.hasGesture() || r.isRedirect())) main.outside(Tab.this, r.getUrl().toString());
            return true;
        }

        @Override
        public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
            if (r.isForMainFrame() || !Core.blocked(r.getUrl().toString())) return null;
            main.runOnUiThread(() -> main.blocked(Tab.this));
            return new WebResourceResponse("text/plain", "utf-8", new ByteArrayInputStream(new byte[0]));
        }

        @Override
        public void onPageStarted(WebView v, String u, Bitmap logo) {
            url = u;
            err = null;
            icon = null;
            blocked = 0;
            loading = true;
            main.update(Tab.this);
        }

        @Override
        public void doUpdateVisitedHistory(WebView v, String u, boolean again) {
            url = u;
            visit();
            main.update(Tab.this);
        }

        @Override
        public void onPageCommitVisible(WebView v, String u) {
            v.setBackgroundColor(android.graphics.Color.WHITE); // situs tanpa warna latar mengira latarnya putih
        }

        @Override
        public void onPageFinished(WebView v, String u) {
            loading = false;
            main.update(Tab.this);
        }

        @Override
        public void onReceivedError(WebView v, WebResourceRequest r, WebResourceError e) {
            if (!r.isForMainFrame()) return;
            url = r.getUrl().toString();
            switch (e.getErrorCode()) {
                case ERROR_HOST_LOOKUP -> fail(Core.tr("Alamat ini tidak ditemukan"), Core.tr("Periksa ejaannya atau koneksi internet"));
                case ERROR_TIMEOUT -> fail(Core.tr("Situs ini terlalu lama menjawab"), Core.tr("Coba lagi sebentar lagi"));
                default -> fail(Core.tr("Situs ini tidak bisa dihubungi"), Core.tr("Periksa koneksi internet, lalu coba lagi"));
            }
        }

        @Override
        public void onReceivedSslError(WebView v, SslErrorHandler h, SslError e) {
            h.cancel();
            if (Core.host(e.getUrl()).equals(Core.host(going))) {
                url = e.getUrl();
                fail(Core.tr("Koneksi ke situs ini tidak aman"), Core.tr("Sertifikatnya bermasalah, jadi Madify tidak membukanya"));
            }
        }

        @Override
        public void onReceivedHttpAuthRequest(WebView v, HttpAuthHandler h, String host, String realm) {
            main.login(h, host);
        }

        @Override
        public boolean onRenderProcessGone(WebView v, RenderProcessGoneDetail d) {
            if (v == web) {
                boolean shown = main.cur == Tab.this;
                sleep();
                // Tab di belakang cukup dimuat ulang saat dibuka lagi.
                if (shown && !home) fail(Core.tr("Halaman ini berhenti bekerja"), Core.tr("Coba lagi sebentar lagi"));
            }
            return true;
        }
    }

    private final class Chrome extends WebChromeClient {
        @Override
        public void onProgressChanged(WebView v, int p) {
            progress = p;
            main.update(Tab.this);
        }

        @Override
        public void onReceivedTitle(WebView v, String t) {
            if (err != null) return;
            title = t;
            if (url.equals(v.getUrl())) visit();
            main.update(Tab.this);
        }

        @Override
        public void onReceivedIcon(WebView v, Bitmap b) {
            icon = b;
            if (!priv) main.keepIcon(Core.host(url), b);
            main.update(Tab.this);
        }

        @Override
        public boolean onCreateWindow(WebView v, boolean dialog, boolean gesture, Message m) {
            if (!gesture) return false;
            Tab t = main.add(priv, Tab.this);
            t.home = t.fromHome = false;
            t.url = "about:blank";
            t.web = t.make();
            ((WebView.WebViewTransport) m.obj).setWebView(t.web);
            m.sendToTarget();
            main.select(t);
            return true;
        }

        @Override
        public void onCloseWindow(WebView v) {
            main.close(Tab.this);
        }

        @Override
        public void onShowCustomView(View v, CustomViewCallback done) {
            main.full(v, done);
        }

        @Override
        public void onHideCustomView() {
            main.unfull();
        }

        @Override
        public boolean onShowFileChooser(WebView v, ValueCallback<Uri[]> done, FileChooserParams p) {
            return main.pickFile(done, p);
        }

        @Override
        public void onPermissionRequest(PermissionRequest r) {
            main.askMedia(r);
        }

        @Override
        public void onGeolocationPermissionsShowPrompt(String origin, GeolocationPermissions.Callback done) {
            main.askPlace(origin, done);
        }
    }
}

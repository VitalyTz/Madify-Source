package io.github.vitalytz.madify;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.AlertDialog;
import android.app.Dialog;
import android.app.DownloadManager;
import android.app.role.RoleManager;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.text.format.DateFormat;
import android.view.GestureDetector;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.webkit.CookieManager;
import android.webkit.GeolocationPermissions;
import android.webkit.HttpAuthHandler;
import android.webkit.MimeTypeMap;
import android.webkit.PermissionRequest;
import android.webkit.URLUtil;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.ScrollView;
import android.widget.TextClock;
import android.widget.TextView;
import android.widget.Toast;
import android.window.OnBackInvokedDispatcher;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.util.ArrayList;
import java.util.Calendar;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Consumer;

/** Satu-satunya layar Madify: bar alamat di atas, halaman di tengah, dan toolbar di bawah. */
public final class MainActivity extends Activity {
    private static final int FILE = 1, ROLE = 2, ASK = 3;
    /** Halaman yang tetap hidup sekaligus; sisanya dilepas dari memori dan dimuat lagi saat dibuka. */
    private static final int LIVE = 8;

    final List<Tab> tabs = new ArrayList<>();
    private final Map<Integer, String> groups = new TreeMap<>();
    private final Map<String, Bitmap> icons = new HashMap<>();
    private final ExecutorService disk = Executors.newSingleThreadExecutor();
    private final Handler clock = new Handler(Looper.getMainLooper());
    Tab cur;
    JSONObject set;
    private SharedPreferences prefs;
    private int blockedAll;

    private FrameLayout root, content;
    private LinearLayout column, top, bottom, strip, omni, findBar;
    private HorizontalScrollView stripBox;
    private View page, progress, snack;
    private Switcher switcher;
    private TextView address, shieldCount, tabCount, findCount;
    private ImageView lock, bookmark;
    private EditText findText;
    private boolean typing, hidden;
    /** Pengaturan sedang terbuka, jadi dibuka lagi setelah tampilan dibangun ulang. */
    boolean inSettings;

    private Bitmap wall;
    private String wallKey = "";
    private View custom;
    private WebChromeClient.CustomViewCallback customDone;
    private ValueCallback<Uri[]> picking;
    private Consumer<Boolean> asked;
    /** Tab yang baru ditutup dan masih bisa dikembalikan, dengan letaknya. */
    private final TreeMap<Integer, Tab> closed = new TreeMap<>();
    private final Runnable forgetClosed = this::commitClosed;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        Core.open(getFilesDir().getPath());
        set = Core.settings();
        prefs = getPreferences(MODE_PRIVATE);
        blockedAll = prefs.getInt("blocked", 0);
        restore();
        build();
        if (saved == null) take(getIntent());
        if (cur == null) select(add(false, null));
        else show();
        getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::back);
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        take(i);
    }

    /** Tautan atau teks dari aplikasi lain. */
    private void take(Intent i) {
        String a = i.getAction(), u = null;
        if (Intent.ACTION_VIEW.equals(a) && i.getData() != null && Set.of("http", "https").contains(String.valueOf(i.getData().getScheme()).toLowerCase())) u = i.getDataString();
        else if (Intent.ACTION_WEB_SEARCH.equals(a)) u = i.getStringExtra("query");
        else if (Intent.ACTION_SEND.equals(a)) u = i.getStringExtra(Intent.EXTRA_TEXT);
        if (u == null || u.isBlank()) return;
        if (switcher != null) closeSwitcher(cur);
        closePage();
        closeOmni();
        Tab t = add(false, null);
        t.external = true;
        select(t);
        // Teks yang dibagikan sering berupa "judul lalu tautan".
        for (String w : u.split("\\s+")) if (w.startsWith("https://") || w.startsWith("http://")) u = w;
        t.go(Core.text("resolve", "q", u));
        show();
    }

    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        build();
    }

    @Override
    protected void onPause() {
        super.onPause();
        keep();
    }

    @Override
    protected void onStop() {
        super.onStop();
        capture();
        Core.ask("flush");
        CookieManager.getInstance().flush();
        prefs.edit().putInt("blocked", blockedAll).apply();
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (level < TRIM_MEMORY_BACKGROUND) return;
        for (Tab t : tabs) if (t != cur) t.sleep();
    }

    // ---- sesi ----

    private void restore() {
        if (!set.optBoolean("restore")) return;
        JSONObject s = (JSONObject) Core.ask("session");
        JSONArray g = s.optJSONArray("groups"), a = s.optJSONArray("tabs");
        for (int i = 0; i < g.length(); i++) groups.put(g.optJSONObject(i).optInt("color"), g.optJSONObject(i).optString("name"));
        Set<String> used = new HashSet<>();
        for (int i = 0; i < a.length(); i++) {
            JSONObject o = a.optJSONObject(i);
            Tab t = new Tab(this, false);
            if (o.optString("url").startsWith("http")) {
                t.restore(o.optString("url"), o.optString("title"));
                used.add(thumbFile(t).getName());
            }
            t.group = groups.containsKey(o.optInt("group")) ? o.optInt("group") : 0;
            tabs.add(t);
        }
        if (!tabs.isEmpty()) cur = tabs.get(Math.min(s.optInt("active"), tabs.size() - 1));
        File[] old = new File(getCacheDir(), "tab").listFiles((d, n) -> !used.contains(n));
        if (old != null) for (File f : old) f.delete();
    }

    private void keep() {
        JSONArray a = new JSONArray(), g = new JSONArray();
        int active = 0;
        for (Tab t : tabs) {
            if (t.priv) continue;
            if (t == cur) active = a.length();
            a.put(Core.obj("url", t.home ? "madify://home" : t.url, "title", t.title, "group", t.group));
        }
        groups.keySet().removeIf(id -> tabs.stream().noneMatch(t -> t.group == id) && closed.values().stream().noneMatch(t -> t.group == id));
        groups.forEach((id, name) -> g.put(Core.obj("color", id, "name", name)));
        Core.ask("keep", "tabs", a, "active", active, "groups", g);
    }

    void change(String key, Object v) {
        set = Core.settings(key, v);
        if (!key.equals("adblock")) return;
        // Skrip pembersihnya dipasang saat WebView dibuat, jadi buat ulang semuanya.
        for (Tab t : tabs) t.sleep();
        show();
    }

    // ---- tab ----

    /** Tab baru di samping induknya, atau di ujung. Null bila tab privat tidak didukung ponsel ini. */
    Tab add(boolean priv, Tab parent) {
        if (priv && !Tab.canHide()) {
            toast(Core.tr("Perbarui Android System WebView untuk memakai tab privat"));
            return null;
        }
        Tab t = new Tab(this, priv);
        int at = tabs.size();
        if (parent != null && parent.priv == priv && tabs.contains(parent)) {
            t.parent = parent;
            t.group = parent.group;
            at = tabs.indexOf(parent) + 1;
            while (at < tabs.size() && tabs.get(at).parent == parent) at++;
        }
        tabs.add(at, t);
        return t;
    }

    void open(String url) {
        closePage();
        cur.go(url);
        show();
    }

    void newTab(boolean priv) {
        Tab t = add(priv, null);
        if (t != null) select(t);
    }

    void background(String url, boolean priv) {
        Tab t = add(priv, priv == cur.priv ? cur : null);
        if (t == null) return;
        t.go(url);
        toast(Core.tr("Dibuka di tab baru"));
        refresh();
    }

    void select(Tab t) {
        if (t == null) return;
        if (t != cur) {
            capture();
            if (cur != null && cur.web != null) cur.web.onPause();
            cur = t;
        }
        closeFind();
        show();
    }

    /** Pasang isi tab yang aktif di layar. */
    void show() {
        if (cur == null || switcher != null) return;
        cur.seen = System.nanoTime();
        cur.wake();
        content.removeAllViews();
        if (cur.home) {
            if (cur.web != null) cur.web.onPause();
            content.addView(cur.priv ? hiddenHome() : home());
        } else {
            if (cur.web != null) {
                if (cur.web.getParent() instanceof android.view.ViewGroup g) g.removeView(cur.web);
                content.addView(cur.web);
                cur.web.onResume();
            }
            if (cur.err != null) content.addView(broken(cur));
        }
        if (cur.priv) getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
        bars(true);
        refresh();
        tabs.stream().filter(t -> t.web != null && t != cur && !t.loading).sorted(Comparator.comparingLong(t -> -t.seen)).skip(LIVE).forEach(Tab::sleep);
    }

    /** Ada yang berubah pada satu tab. */
    void update(Tab t) {
        if (cur == null || switcher != null) return;
        if (t != cur) {
            if (t.group != 0 && t.group == cur.group) strip();
            return;
        }
        boolean broken = content.getChildCount() > 0 && "broken".equals(content.getChildAt(content.getChildCount() - 1).getTag());
        if (broken != (t.err != null) && !t.home) show();
        else refresh();
    }

    void close(Tab t) {
        close(List.of(t));
    }

    void close(List<Tab> ts) {
        ts = new ArrayList<>(ts);
        ts.retainAll(tabs);
        if (ts.isEmpty()) return;
        commitClosed();
        for (Tab t : ts) closed.put(tabs.indexOf(t), t);
        String what = ts.size() == 1 ? ts.get(0).label() : Core.trf("{} tab", ts.size());
        int at = tabs.indexOf(cur);
        boolean gone = ts.contains(cur);
        tabs.removeAll(ts);
        if (gone) {
            Tab was = cur;
            if (was.web != null) was.web.onPause();
            cur = was.parent != null && tabs.contains(was.parent) ? was.parent : near(at, was.priv);
            if (cur == null) cur = near(at, !was.priv);
            content.removeAllViews();
            if (cur == null && switcher == null) cur = add(false, null);
            show();
        }
        refresh();
        snack(Core.trf("{} ditutup", what), Core.tr("Urungkan"), this::undo);
        clock.postDelayed(forgetClosed, 6000);
    }

    /** Tab terdekat dari letak itu dengan jenis yang sama. */
    private Tab near(int at, boolean priv) {
        Tab best = null;
        for (int i = 0; i < tabs.size(); i++) if (tabs.get(i).priv == priv && (best == null || i <= at)) best = tabs.get(i);
        return best;
    }

    private void undo() {
        clock.removeCallbacks(forgetClosed);
        closed.forEach((i, t) -> tabs.add(Math.min(i, tabs.size()), t));
        Tab t = closed.firstEntry().getValue();
        closed.clear();
        hideSnack();
        if (switcher != null) {
            if (cur == null) cur = t;
            switcher.fill();
        } else {
            select(t);
        }
    }

    private void commitClosed() {
        clock.removeCallbacks(forgetClosed);
        closed.values().forEach(Tab::drop);
        closed.clear();
        hideSnack();
        if (tabs.stream().noneMatch(t -> t.priv)) Tab.burn();
        keep();
    }

    private void swipe(int way) {
        List<Tab> same = new ArrayList<>();
        for (Tab t : tabs) if (t.priv == cur.priv) same.add(t);
        int i = same.indexOf(cur) + way;
        if (i >= 0 && i < same.size()) select(same.get(i));
    }

    // ---- grup ----

    int groupColor(int g) {
        return Ui.GROUPS[(g - 1) % Ui.GROUPS.length];
    }

    String groupName(int g) {
        String n = groups.getOrDefault(g, "");
        return n.isEmpty() ? Core.trf("{} tab", tabs.stream().filter(t -> t.group == g).count()) : n;
    }

    /** Gabungkan beberapa tab ke grup milik `to`, atau buat grup baru bersamanya. */
    void join(List<Tab> ts, Tab to) {
        // Grup yang diseret ke tab tunggal mempertahankan nama dan warnanya.
        int g = to.group != 0 || ts.isEmpty() ? to.group : ts.get(0).group;
        if (g == 0) {
            g = 1;
            while (groups.containsKey(g)) g++;
            groups.put(g, "");
        }
        to.group = g;
        tabs.removeAll(ts);
        int at = tabs.indexOf(to) + 1;
        while (at < tabs.size() && tabs.get(at).group == g) at++;
        tabs.addAll(at, ts);
        for (Tab t : ts) t.group = g;
        refresh();
    }

    void pickGroup(Tab t) {
        List<Integer> ids = new ArrayList<>();
        List<String> names = new ArrayList<>(List.of(Core.tr("Grup baru")));
        for (int g : groups.keySet()) {
            if (tabs.stream().noneMatch(x -> x.group == g && x.priv == t.priv)) continue;
            ids.add(g);
            names.add(groupName(g));
        }
        Consumer<Integer> put = i -> {
            if (i == 0) join(new ArrayList<>(), t);
            else tabs.stream().filter(x -> x.group == ids.get(i - 1)).findFirst().ifPresent(x -> join(new ArrayList<>(List.of(t)), x));
            if (switcher != null) switcher.fill();
            refresh();
        };
        if (ids.isEmpty()) {
            put.accept(0);
            return;
        }
        new AlertDialog.Builder(this).setTitle(Core.tr("Tambahkan tab ke grup")).setItems(names.toArray(new String[0]), (d, i) -> put.accept(i)).show();
    }

    void renameGroup(int g) {
        EditText e = field(Core.tr("Nama grup"), null);
        e.setText(groups.getOrDefault(g, ""));
        ask(Core.tr("Ganti nama grup"), e, Core.tr("Simpan"), () -> {
            groups.put(g, e.getText().toString().trim());
            if (switcher != null) switcher.fill();
        });
    }

    // ---- pratinjau dan logo ----

    private void capture() {
        if (cur == null || switcher != null || content.getWidth() == 0 || content.getChildCount() == 0) return;
        float k = 0.45f;
        Bitmap b = Bitmap.createBitmap(Math.max(1, (int) (content.getWidth() * k)), Math.max(1, (int) (content.getHeight() * k)), Bitmap.Config.RGB_565);
        Canvas c = new Canvas(b);
        c.scale(k, k);
        c.drawColor(Ui.page);
        content.draw(c);
        cur.thumb = b;
        if (cur.priv || cur.home || cur.err != null) return;
        File f = thumbFile(cur);
        disk.execute(() -> write(f, b, Bitmap.CompressFormat.JPEG));
    }

    private File thumbFile(Tab t) {
        return new File(new File(getCacheDir(), "tab"), Integer.toHexString(t.url.hashCode()) + ".jpg");
    }

    Bitmap thumb(Tab t) {
        if (t.thumb == null && !t.priv && !t.home) t.thumb = BitmapFactory.decodeFile(thumbFile(t).getPath());
        return t.thumb;
    }

    private static void write(File f, Bitmap b, Bitmap.CompressFormat as) {
        f.getParentFile().mkdirs();
        try (FileOutputStream o = new FileOutputStream(f)) {
            b.compress(as, 80, o);
        } catch (IOException e) {
            f.delete(); // hanya hiasan: tanpa berkas ini, huruf depan situs yang tampil
        }
    }

    private File iconFile(String host) {
        return new File(new File(getFilesDir(), "ikon"), host.replaceAll("[^A-Za-z0-9.-]", "_") + ".png");
    }

    void keepIcon(String host, Bitmap b) {
        if (host.isEmpty()) return;
        icons.put(host, b);
        disk.execute(() -> write(iconFile(host), b, Bitmap.CompressFormat.PNG));
    }

    Bitmap icon(String host) {
        if (!icons.containsKey(host)) icons.put(host, BitmapFactory.decodeFile(iconFile(host).getPath()));
        return icons.get(host);
    }

    // ---- layar ----

    void build() {
        Ui.load(this);
        boolean again = inSettings, tabsShown = switcher != null, tabsPriv = tabsShown && switcher.priv;
        if (cur != null && cur.web != null) content.removeAllViews();
        switcher = null;
        page = snack = null;
        omni = null;
        typing = hidden = false;

        root = new FrameLayout(this);
        root.setBackgroundColor(Ui.bar);
        root.setOnApplyWindowInsetsListener((v, in) -> {
            Insets b = in.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout()), k = in.getInsets(WindowInsets.Type.ime());
            if (custom != null) v.setPadding(0, 0, 0, 0);
            else v.setPadding(b.left, b.top, b.right, Math.max(b.bottom, k.bottom));
            typing = k.bottom > 0;
            bars(!hidden);
            return WindowInsets.CONSUMED;
        });
        root.setOnHierarchyChangeListener(new ViewGroup.OnHierarchyChangeListener() {
            @Override public void onChildViewAdded(View p, View c) { covered(); }
            @Override public void onChildViewRemoved(View p, View c) { covered(); }
        });
        column = Ui.column(this);
        root.addView(column);

        top = topBar();
        column.addView(top, Ui.size(Ui.FILL, Ui.dp(56), 0));
        progress = new View(this);
        progress.setBackground(Ui.fire(0));
        progress.setPivotX(0);
        column.addView(progress, Ui.size(Ui.FILL, Ui.dp(2), 0));
        content = new FrameLayout(this);
        content.setBackgroundColor(Ui.page);
        column.addView(content, Ui.size(Ui.FILL, 0, 1));
        findBar = findBar();
        column.addView(findBar, Ui.size(Ui.FILL, Ui.dp(52), 0));
        strip = Ui.row(this);
        stripBox = new HorizontalScrollView(this);
        stripBox.setHorizontalScrollBarEnabled(false);
        stripBox.setFillViewport(true);
        stripBox.addView(strip);
        column.addView(stripBox, Ui.size(Ui.FILL, Ui.dp(44), 0));
        bottom = bottomBar();
        column.addView(bottom, Ui.size(Ui.FILL, Ui.dp(54), 0));
        setContentView(root);

        int light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        getWindow().getInsetsController().setSystemBarsAppearance(Ui.dark ? 0 : light, light);
        getWindow().setNavigationBarContrastEnforced(false);
        if (custom != null) root.addView(custom);
        show();
        if (tabsShown) openSwitcher(tabsPriv, 0);
        if (again) Pages.settings(this);
    }

    /** Hanya lapisan teratas yang boleh terbaca TalkBack; yang tertutup tidak kelihatan. */
    private void covered() {
        boolean under = false;
        for (int i = root.getChildCount() - 1; i >= 0; i--) {
            View v = root.getChildAt(i);
            if (v == snack) continue;
            v.setImportantForAccessibility(under ? View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS : View.IMPORTANT_FOR_ACCESSIBILITY_AUTO);
            under = true;
        }
    }

    private LinearLayout topBar() {
        LinearLayout bar = Ui.row(this);
        bar.setPadding(Ui.dp(10), Ui.dp(6), Ui.dp(4), Ui.dp(6));
        LinearLayout pill = Ui.row(this);
        pill.setBackground(Ui.tap(Ui.box(Ui.field, 22), 22));
        lock = Ui.icon(this, R.drawable.ic_search, Ui.dim);
        pill.addView(lock, Ui.size(Ui.dp(20), Ui.dp(20), 14, 0, 8, 0));
        address = Ui.line(this, "", 15.5f, Ui.text);
        pill.addView(address, Ui.size(0, Ui.WRAP, 1));
        pill.setContentDescription(Core.tr("Kotak alamat"));
        pill.setOnClickListener(v -> openOmni());
        GestureDetector g = new GestureDetector(this, new GestureDetector.SimpleOnGestureListener() {
            @Override
            public boolean onFling(MotionEvent a, MotionEvent b, float vx, float vy) {
                if (a == null) return false;
                float dx = b.getX() - a.getX(), dy = b.getRawY() - a.getRawY();
                if (Math.abs(dx) > Ui.dp(50) && Math.abs(dx) > 2 * Math.abs(dy)) swipe(dx < 0 ? 1 : -1);
                else if (dy > Ui.dp(30)) openSwitcher(cur.priv, 0);
                else return false;
                return true;
            }
        });
        pill.setOnTouchListener((v, e) -> {
            if (!g.onTouchEvent(e)) return false;
            e.setAction(MotionEvent.ACTION_CANCEL); // sudah jadi usapan, bukan ketukan
            return false;
        });
        bar.addView(pill, Ui.size(0, Ui.dp(44), 1));
        FrameLayout shield = new FrameLayout(this);
        shield.setBackground(Ui.tap(null, 24));
        shield.addView(Ui.icon(this, R.drawable.ic_shield, Ui.accent));
        shieldCount = Ui.label(this, "", 9.5f, 0xffffffff);
        shieldCount.setBackground(Ui.box(0xff5a5661, 8));
        shieldCount.setPadding(Ui.dp(4), 0, Ui.dp(4), 0);
        FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(Ui.WRAP, Ui.WRAP, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        p.setMargins(Ui.dp(14), Ui.dp(5), 0, 0);
        shield.addView(shieldCount, p);
        shield.setContentDescription(Core.tr("Blokir iklan dan pelacak"));
        shield.setOnClickListener(v -> shields());
        bar.addView(shield, Ui.size(Ui.dp(48), Ui.dp(44), 0));
        return bar;
    }

    private LinearLayout bottomBar() {
        LinearLayout bar = Ui.row(this);
        tool(bar, Ui.button(this, R.drawable.ic_home, Core.tr("Home page"), () -> {
            cur.toHome();
            show();
        }));
        bookmark = Ui.button(this, R.drawable.ic_bookmark, Core.tr("Bookmark"), () -> Pages.bookmarks(this));
        tool(bar, bookmark);
        tool(bar, Ui.button(this, R.drawable.ic_search, Core.tr("Cari"), this::openOmni));
        FrameLayout box = new FrameLayout(this);
        tabCount = Ui.count(this, 1, Ui.text);
        box.addView(tabCount, new FrameLayout.LayoutParams(Ui.dp(22), Ui.dp(22), Gravity.CENTER));
        box.setBackground(Ui.tap(null, 24));
        box.setContentDescription(Core.tr("Semua tab"));
        box.setOnClickListener(v -> openSwitcher(cur.priv, 0));
        box.setOnLongClickListener(v -> {
            Ui.pop(v,
                Core.tr("Tab baru"), (Runnable) () -> newTab(false),
                Core.tr("Tab privat baru"), (Runnable) () -> newTab(true),
                Core.tr("Tutup tab"), (Runnable) () -> close(cur),
                Core.tr("Tambahkan tab ke grup"), (Runnable) () -> pickGroup(cur));
            return true;
        });
        tool(bar, box);
        tool(bar, Ui.button(this, R.drawable.ic_menu, Core.tr("Menu"), this::menu));
        return bar;
    }

    private void tool(LinearLayout bar, View v) {
        FrameLayout cell = new FrameLayout(this);
        cell.addView(v, new FrameLayout.LayoutParams(Ui.dp(56), Ui.dp(48), Gravity.CENTER));
        bar.addView(cell, Ui.size(0, Ui.FILL, 1));
    }

    /** Tampilkan atau sembunyikan kedua bar tanpa membuat isi halaman melompat. */
    void bars(boolean on) {
        if (custom != null) return;
        boolean was = top.getVisibility() == View.VISIBLE;
        hidden = !on;
        top.setVisibility(on ? View.VISIBLE : View.GONE);
        boolean low = on && !typing;
        bottom.setVisibility(low ? View.VISIBLE : View.GONE);
        stripBox.setVisibility(low && cur != null && cur.group != 0 ? View.VISIBLE : View.GONE);
        if (was == on || cur == null || cur.web == null || cur.home || cur.web.getScrollY() == 0) return;
        cur.web.scrollBy(0, on ? Ui.dp(56) : -Ui.dp(56));
    }

    void refresh() {
        if (cur == null) return;
        boolean web = !cur.home;
        address.setText(web ? shown(cur.url) : Core.tr("Cari di web atau ketik alamat"));
        address.setTextColor(web ? Ui.text : Ui.dim);
        boolean open = cur.url.startsWith("http:") || cur.err != null;
        lock.setImageResource(cur.priv ? R.drawable.ic_glasses : !web ? R.drawable.ic_search : open ? R.drawable.ic_warn : R.drawable.ic_lock);
        lock.setContentDescription(web ? Core.tr(open ? "Koneksi ke situs ini tidak aman" : "Koneksi aman") : null);
        shieldCount.setText(String.valueOf(cur.blocked));
        shieldCount.setVisibility(web && cur.blocked > 0 ? View.VISIBLE : View.GONE);
        progress.setVisibility(web && cur.loading && cur.progress < 100 ? View.VISIBLE : View.INVISIBLE);
        progress.setScaleX(Math.max(0.05f, cur.progress / 100f));
        int n = 0;
        for (Tab t : tabs) if (t.priv == cur.priv) n++;
        tabCount.setText(n > 99 ? ":D" : String.valueOf(n));
        boolean marked = web && marked(cur.url);
        bookmark.setImageResource(marked ? R.drawable.ic_bookmark_on : R.drawable.ic_bookmark);
        bookmark.setImageTintList(ColorStateList.valueOf(marked ? Ui.accent : Ui.text));
        strip();
    }

    private static String shown(String url) {
        String h = Core.host(url);
        return h.isEmpty() ? url : h;
    }

    private boolean marked(String url) {
        JSONArray a = Core.list("marks");
        for (int i = 0; i < a.length(); i++) if (a.optJSONObject(i).optString("url").equals(url)) return true;
        return false;
    }

    /** Deretan situs satu grup di atas toolbar bawah. */
    private void strip() {
        boolean on = cur.group != 0 && !hidden && !typing;
        stripBox.setVisibility(on ? View.VISIBLE : View.GONE);
        strip.removeAllViews();
        if (!on) return;
        int g = cur.group;
        strip.addView(Ui.button(this, R.drawable.ic_grid, groupName(g), () -> openSwitcher(cur.priv, g)), Ui.size(Ui.dp(48), Ui.FILL, 0));
        for (Tab t : tabs) {
            if (t.group != g) continue;
            ImageView v = new ImageView(this);
            if (t.home) v.setImageResource(R.drawable.logo);
            else Ui.site(v, t.icon != null ? t.icon : icon(Core.host(t.url)), Core.host(t.url));
            v.setPadding(Ui.dp(7), Ui.dp(7), Ui.dp(7), Ui.dp(7));
            GradientDrawable ring = Ui.box(t == cur ? Ui.hover : 0, 12);
            if (t == cur) ring.setStroke(Ui.dp(2), groupColor(g));
            v.setBackground(ring);
            v.setContentDescription(t.label());
            v.setOnClickListener(x -> {
                if (t == cur) openSwitcher(t.priv, g);
                else select(t);
            });
            strip.addView(v, Ui.size(Ui.dp(38), Ui.dp(38), 4, 0, 4, 0));
        }
        strip.addView(new View(this), Ui.size(0, 1, 1));
        strip.addView(Ui.button(this, R.drawable.ic_plus, Core.tr("Tab baru"), () -> {
            Tab t = add(cur.priv, null);
            t.group = g;
            select(t);
        }), Ui.size(Ui.dp(48), Ui.FILL, 0));
    }

    // ---- home page ----

    private View home() {
        FrameLayout box = new FrameLayout(this);
        ImageView back = new ImageView(this);
        back.setScaleType(ImageView.ScaleType.CENTER_CROP);
        back.setTag("wall");
        back.setBackgroundColor(getColor(R.color.night));
        box.addView(back);
        View shade = new View(this);
        shade.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, new int[] {0x66000000, 0x22000000, 0x66000000}));
        box.addView(shade);
        repaint(back);

        LinearLayout in = Ui.column(this);
        in.setGravity(Gravity.CENTER_HORIZONTAL);
        in.setPadding(Ui.dp(20), Ui.dp(28), Ui.dp(20), Ui.dp(24));
        TextClock time = new TextClock(this);
        time.setTextSize(68);
        time.setTextColor(Color.WHITE);
        time.setTypeface(android.graphics.Typeface.create("sans-serif-light", 0));
        time.setFormat12Hour("h:mm");
        time.setShadowLayer(12, 0, 2, 0x80000000);
        in.addView(time, Ui.size(Ui.WRAP, Ui.WRAP, 0));
        int h = Calendar.getInstance().get(Calendar.HOUR_OF_DAY);
        String hello = Core.tr(h < 4 || h > 18 ? "Selamat malam" : h < 11 ? "Selamat pagi" : h < 15 ? "Selamat siang" : "Selamat sore");
        Locale lang = Locale.forLanguageTag(new String[] {"en", "id", "es", "zh"}[Math.min(3, set.optInt("lang"))]);
        TextView date = Ui.label(this, hello + "  ·  " + DateFormat.format(DateFormat.getBestDateTimePattern(lang, "EEEEdMMMM"), Calendar.getInstance()), 15, Color.WHITE);
        date.setShadowLayer(8, 0, 1, 0xa0000000);
        in.addView(date, Ui.size(Ui.WRAP, Ui.WRAP, 0, 0, 0, 26));

        LinearLayout find = Ui.row(this);
        find.setBackground(Ui.tap(Ui.box(Ui.field & 0xe8ffffff, 27), 27));
        ImageView logo = new ImageView(this);
        logo.setImageResource(R.drawable.logo);
        find.addView(logo, Ui.size(Ui.dp(26), Ui.dp(26), 18, 0, 12, 0));
        find.addView(Ui.line(this, Core.tr("Cari di web atau ketik alamat"), 15.5f, Ui.dim), Ui.size(0, Ui.WRAP, 1));
        find.addView(Ui.icon(this, R.drawable.ic_search, Ui.dim), Ui.size(Ui.dp(24), Ui.dp(24), 8, 0, 18, 0));
        find.setOnClickListener(v -> openOmni());
        in.addView(find, Ui.size(Ui.FILL, Ui.dp(54), 0));

        JSONArray m = Core.list("marks");
        for (int r = 0; r < 2 && r * 4 < m.length(); r++) {
            LinearLayout row = Ui.row(this);
            for (int c = 0; c < 4; c++) {
                JSONObject o = m.optJSONObject(r * 4 + c);
                row.addView(o == null ? new View(this) : tile(o.optString("url"), o.optString("title")), Ui.size(0, Ui.WRAP, 1));
            }
            in.addView(row, Ui.size(Ui.FILL, Ui.WRAP, 0, r == 0 ? 26 : 14, 0, 0));
        }

        LinearLayout stat = Ui.row(this);
        stat.setBackground(Ui.box(0x73000000, 18));
        stat.setPadding(Ui.dp(14), Ui.dp(9), Ui.dp(16), Ui.dp(9));
        stat.addView(Ui.icon(this, R.drawable.ic_shield, 0xffffa63a), Ui.size(Ui.dp(22), Ui.dp(22), 0, 0, 10, 0));
        stat.addView(Ui.label(this, Core.trf("{} iklan dan pelacak diblokir", String.format(lang, "%,d", blockedAll)), 13.5f, Color.WHITE));
        in.addView(stat, Ui.size(Ui.WRAP, Ui.WRAP, 0, 30, 0, 0));

        ScrollView s = new ScrollView(this);
        s.setVerticalScrollBarEnabled(false);
        s.addView(in);
        box.addView(s);
        return box;
    }

    private View tile(String url, String title) {
        LinearLayout t = Ui.column(this);
        t.setGravity(Gravity.CENTER_HORIZONTAL);
        FrameLayout f = new FrameLayout(this);
        f.setBackground(Ui.box(Ui.field & 0xe8ffffff, 18));
        ImageView v = new ImageView(this);
        Ui.site(v, icon(Core.host(url)), Core.host(url));
        f.addView(v, new FrameLayout.LayoutParams(Ui.dp(28), Ui.dp(28), Gravity.CENTER));
        t.addView(f, Ui.size(Ui.dp(58), Ui.dp(58), 0));
        TextView n = Ui.line(this, title, 12.5f, Color.WHITE);
        n.setGravity(Gravity.CENTER);
        n.setShadowLayer(8, 0, 1, 0xc0000000);
        t.addView(n, Ui.size(Ui.dp(76), Ui.WRAP, 0, 6, 0, 0));
        t.setContentDescription(title);
        t.setOnClickListener(x -> open(url));
        t.setOnLongClickListener(x -> {
            Ui.pop(x,
                Core.tr("Buka di tab baru"), (Runnable) () -> background(url, false),
                Core.tr("Buka di tab privat"), (Runnable) () -> background(url, true),
                Core.tr("Hapus bookmark"), (Runnable) () -> {
                    Core.ask("mark", "url", url, "title", title);
                    show();
                });
            return true;
        });
        return t;
    }

    void repaint() {
        if (switcher == null) show();
    }

    /** Wallpaper dilukis inti Rust di thread lain, lalu disimpan sampai tema, jam, atau ukurannya berubah. */
    private void repaint(ImageView v) {
        android.graphics.Rect r = getWindowManager().getCurrentWindowMetrics().getBounds();
        int scene = Pages.wall(this), hour = Calendar.getInstance().get(Calendar.HOUR_OF_DAY), w = r.width(), h = r.height();
        String key = scene + "/" + (scene == 0 ? hour : 0) + "/" + w + "x" + h;
        if (wall != null) v.setImageBitmap(wall);
        if (key.equals(wallKey)) return;
        wallKey = key;
        disk.execute(() -> {
            // Versi kecilnya dulu, supaya langsung ada gambar.
            for (int cut : new int[] {4, 1}) {
                int x = w / cut, y = h / cut;
                Bitmap b = Bitmap.createBitmap(Core.paint(scene, hour, x, y), x, y, Bitmap.Config.ARGB_8888);
                runOnUiThread(() -> {
                    if (!key.equals(wallKey)) return;
                    wall = b;
                    ImageView now = root.findViewWithTag("wall");
                    if (now != null) now.setImageBitmap(b);
                });
            }
        });
    }

    private View hiddenHome() {
        return message(R.drawable.ic_glasses, Core.tr("Tab privat"), Core.tr("Tab privat tidak menyimpan riwayat. Cookie-nya dihapus setelah semua tab privat ditutup."));
    }

    private LinearLayout message(int icon, String head, String why) {
        LinearLayout l = Ui.column(this);
        l.setGravity(Gravity.CENTER);
        l.setPadding(Ui.dp(36), 0, Ui.dp(36), Ui.dp(40));
        l.setBackgroundColor(Ui.page);
        ImageView v = Ui.icon(this, icon, Ui.accent);
        v.setScaleType(ImageView.ScaleType.FIT_CENTER);
        l.addView(v, Ui.size(Ui.dp(64), Ui.dp(64), 0, 0, 0, 18));
        TextView t = Ui.label(this, head, 21, Ui.text), s = Ui.label(this, why, 15, Ui.dim);
        t.setGravity(Gravity.CENTER);
        s.setGravity(Gravity.CENTER);
        l.addView(t, Ui.size(Ui.WRAP, Ui.WRAP, 0, 0, 0, 8));
        l.addView(s);
        return l;
    }

    private View broken(Tab t) {
        LinearLayout l = message(R.drawable.ic_warn, t.err[0], t.err[1]);
        TextView again = Ui.label(this, Core.tr("Coba lagi"), 15, Color.WHITE);
        again.setBackground(Ui.tap(Ui.fire(22), 22));
        again.setPadding(Ui.dp(26), Ui.dp(12), Ui.dp(26), Ui.dp(12));
        again.setOnClickListener(v -> {
            t.reload();
            show();
        });
        l.addView(again, Ui.size(Ui.WRAP, Ui.WRAP, 0, 24, 0, 0));
        ScrollView s = new ScrollView(this); // layar mendatar terlalu pendek untuk semuanya
        s.setTag("broken");
        s.setFillViewport(true);
        s.setBackgroundColor(Ui.page);
        s.addView(l);
        return s;
    }

    // ---- lapisan: daftar tab, halaman bawaan, kotak alamat ----

    void openSwitcher(boolean priv, int group) {
        if (switcher != null) return;
        capture();
        keyboard(null);
        if (priv) getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        switcher = new Switcher(this, priv, group);
        root.addView(switcher, 1);
        switcher.setAlpha(0);
        switcher.animate().alpha(1).setDuration(120);
    }

    void closeSwitcher(Tab t) {
        if (switcher == null) {
            select(t);
            return;
        }
        if (t == null) return; // tab privat tidak didukung
        keyboard(null);
        root.removeView(switcher);
        switcher = null;
        select(t);
    }

    void page(View v) {
        closePage();
        page = v;
        root.addView(v);
    }

    void closePage() {
        if (page == null) return;
        keyboard(null);
        root.removeView(page);
        page = null;
        inSettings = false;
        if (cur != null && cur.home) show();
    }

    private void openOmni() {
        if (omni != null) return;
        omni = Ui.column(this);
        omni.setBackgroundColor(Ui.page);
        omni.setClickable(true);
        LinearLayout head = Ui.row(this);
        head.setBackgroundColor(Ui.bar);
        head.setPadding(Ui.dp(4), Ui.dp(6), Ui.dp(10), Ui.dp(6));
        head.addView(Ui.button(this, R.drawable.ic_back, Core.tr("Kembali"), this::closeOmni), Ui.size(Ui.dp(48), Ui.dp(44), 0));
        Pages.Sites found = new Pages.Sites(this, null);
        ListView list = new ListView(this);
        list.setDivider(null);
        TextView search = Ui.line(this, "", 15.5f, Ui.text);
        EditText e = field(Core.tr("Cari di web atau ketik alamat"), q -> {
            found.all = q.isEmpty() ? Core.list("marks") : Core.list("suggest", "q", q);
            found.notifyDataSetChanged();
            search.setText(q);
            ((View) search.getParent()).setVisibility(q.isEmpty() ? View.GONE : View.VISIBLE);
        });
        e.setId(View.generateViewId());
        e.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        e.setImeOptions(EditorInfo.IME_ACTION_GO | EditorInfo.IME_FLAG_NO_FULLSCREEN | (cur.priv ? EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING : 0));
        e.setOnEditorActionListener((v, id, key) -> {
            if (key != null && key.getAction() != android.view.KeyEvent.ACTION_DOWN) return true;
            typed(v.getText().toString());
            return true;
        });
        head.addView(e, Ui.size(0, Ui.dp(44), 1));
        head.addView(Ui.button(this, R.drawable.ic_close, Core.tr("Hapus"), () -> e.setText("")), Ui.size(Ui.dp(44), Ui.dp(44), 0));
        omni.addView(head, Ui.size(Ui.FILL, Ui.dp(56), 0));
        LinearLayout go = Ui.row(this);
        go.addView(Ui.icon(this, R.drawable.ic_search, Ui.dim), Ui.size(Ui.dp(26), Ui.dp(26), 18, 0, 16, 0));
        go.addView(search, Ui.size(0, Ui.dp(52), 1));
        search.setGravity(Gravity.CENTER_VERTICAL);
        go.setOnClickListener(v -> typed(search.getText().toString()));
        omni.addView(go);
        list.setAdapter(found);
        list.setOnItemClickListener((p, v, i, id) -> typed(found.getItem(i).optString("url")));
        omni.addView(list, Ui.size(Ui.FILL, 0, 1));
        root.addView(omni);
        e.setText(cur.home ? "" : cur.url);
        e.selectAll();
        keyboard(e);
    }

    private void typed(String q) {
        if (q.isBlank()) return;
        closeOmni();
        cur.go(Core.text("resolve", "q", q));
        show();
    }

    private void closeOmni() {
        if (omni == null) return;
        keyboard(null);
        root.removeView(omni);
        omni = null;
    }

    /** Buka papan ketik untuk kotak ini, atau tutup bila null. */
    private void keyboard(EditText e) {
        InputMethodManager m = getSystemService(InputMethodManager.class);
        if (e == null) {
            m.hideSoftInputFromWindow(root.getWindowToken(), 0);
            return;
        }
        e.requestFocus();
        e.post(() -> m.showSoftInput(e, 0));
    }

    /** Kotak ketik bulat; `changed` dipanggil setiap isinya berubah. */
    EditText field(String hint, Consumer<String> changed) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setTextSize(15.5f);
        e.setTextColor(Ui.text);
        e.setHintTextColor(Ui.dim);
        e.setSingleLine();
        e.setBackground(Ui.box(Ui.field, 22));
        e.setPadding(Ui.dp(18), Ui.dp(8), Ui.dp(18), Ui.dp(8));
        if (changed != null) e.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void onTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void afterTextChanged(Editable s) {
                changed.accept(s.toString().trim());
            }
        });
        return e;
    }

    // ---- Kembali ----

    private void back() {
        if (custom != null) {
            unfull();
        } else if (omni != null) {
            closeOmni();
        } else if (page != null) {
            closePage();
        } else if (switcher != null) {
            if (switcher.back()) return;
            Tab t = cur != null ? cur : add(false, null);
            closeSwitcher(t);
        } else if (findBar.getVisibility() == View.VISIBLE) {
            closeFind();
        } else if (cur.back()) {
            show();
        } else if (cur.parent != null && tabs.contains(cur.parent)) {
            close(cur);
        } else {
            boolean outside = cur.external;
            if (outside) close(cur);
            moveTaskToBack(true);
        }
    }

    // ---- menu ----

    private void menu() {
        Dialog d = new Dialog(this);
        d.requestWindowFeature(Window.FEATURE_NO_TITLE);
        LinearLayout l = Ui.column(this);
        l.setPadding(Ui.dp(8), Ui.dp(10), Ui.dp(8), Ui.dp(10));
        boolean web = !cur.home;
        LinearLayout quick = Ui.row(this);
        boolean marked = web && marked(cur.url);
        quick(d, quick, R.drawable.ic_forward, Core.tr("Maju"), cur.canForward(), () -> {
            cur.forward();
            show();
        });
        quick(d, quick, marked ? R.drawable.ic_bookmark_on : R.drawable.ic_bookmark, Core.tr(marked ? "Hapus bookmark" : "Tambah bookmark"), web, () -> {
            Object now = Core.ask("mark", "url", cur.url, "title", cur.label());
            toast(Core.tr(Boolean.TRUE.equals(now) ? "Bookmark disimpan" : "Bookmark dihapus"));
            refresh();
        });
        quick(d, quick, R.drawable.ic_share, Core.tr("Bagikan"), web, () -> share(cur.url));
        quick(d, quick, cur.loading ? R.drawable.ic_close : R.drawable.ic_reload, Core.tr(cur.loading ? "Berhenti memuat" : "Muat ulang"), web, () -> {
            if (cur.loading && cur.web != null) cur.web.stopLoading();
            else cur.reload();
            show();
        });
        l.addView(quick, Ui.size(Ui.FILL, Ui.dp(52), 0));
        item(d, l, R.drawable.ic_plus, Core.tr("Tab baru"), () -> newTab(false));
        item(d, l, R.drawable.ic_glasses, Core.tr("Tab privat baru"), () -> newTab(true));
        item(d, l, R.drawable.ic_history, Core.tr("Riwayat"), () -> Pages.history(this));
        item(d, l, R.drawable.ic_download, Core.tr("Unduhan"), () -> start(new Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)));
        item(d, l, R.drawable.ic_bookmark, Core.tr("Bookmark"), () -> Pages.bookmarks(this));
        if (web) {
            item(d, l, R.drawable.ic_find, Core.tr("Cari di halaman"), this::openFind);
            item(d, l, R.drawable.ic_reader, Core.tr("Mode Baca"), this::reader);
            item(d, l, R.drawable.ic_desktop, Core.tr(cur.desktop ? "Situs versi ponsel" : "Situs versi desktop"), () -> cur.setDesktop(!cur.desktop));
        }
        item(d, l, R.drawable.ic_settings, Core.tr("Pengaturan"), () -> Pages.settings(this));
        item(d, l, R.drawable.ic_exit, Core.tr("Keluar"), () -> {
            commitClosed();
            finishAndRemoveTask();
        });
        ScrollView s = new ScrollView(this);
        s.addView(l);
        d.setContentView(s);
        Window w = d.getWindow();
        w.setBackgroundDrawable(Ui.box(Ui.field, 24));
        w.setGravity(Gravity.BOTTOM);
        w.setLayout(Math.min(Ui.dp(420), getWindowManager().getCurrentWindowMetrics().getBounds().width() - Ui.dp(16)), Ui.WRAP);
        w.getAttributes().y = Ui.dp(8);
        w.setWindowAnimations(android.R.style.Animation_InputMethod);
        d.show();
    }

    private void quick(Dialog d, LinearLayout to, int icon, String what, boolean on, Runnable run) {
        ImageView v = Ui.button(this, icon, what, () -> {
            d.dismiss();
            run.run();
        });
        v.setEnabled(on);
        v.setAlpha(on ? 1 : 0.35f);
        to.addView(v, Ui.size(0, Ui.FILL, 1));
    }

    private void item(Dialog d, LinearLayout to, int icon, String name, Runnable run) {
        LinearLayout r = Ui.row(this);
        r.setBackground(Ui.tap(null, 14));
        r.addView(Ui.icon(this, icon, Ui.accent), Ui.size(Ui.dp(24), Ui.dp(24), 14, 0, 18, 0));
        r.addView(Ui.line(this, name, 15.5f, Ui.text), Ui.size(0, Ui.WRAP, 1));
        r.setOnClickListener(v -> {
            d.dismiss();
            run.run();
        });
        to.addView(r, Ui.size(Ui.FILL, Ui.dp(48), 0));
    }

    /** Panel perisai: jumlah yang diblokir di halaman ini dan sakelarnya. */
    private void shields() {
        boolean on = set.optBoolean("adblock");
        new AlertDialog.Builder(this)
            .setTitle(Core.tr("Blokir iklan dan pelacak"))
            .setMessage((cur.home ? "" : shown(cur.url) + "\n") + Core.trf("{} iklan dan pelacak diblokir", cur.home ? blockedAll : cur.blocked))
            .setPositiveButton(Core.tr(on ? "Matikan" : "Aktifkan"), (d, i) -> change("adblock", !on))
            .setNegativeButton(Core.tr("Tutup"), null).show();
    }

    void blocked(Tab t) {
        t.blocked++;
        blockedAll++;
        if (t != cur || switcher != null) return;
        shieldCount.setText(String.valueOf(t.blocked));
        shieldCount.setVisibility(View.VISIBLE);
    }

    private void reader() {
        if (cur.web == null) return;
        cur.web.evaluateJavascript(Core.text("reader", "dark", Ui.dark), r -> {
            if ("\"none\"".equals(r)) toast(Core.tr("Tidak ada artikel yang bisa dibaca di halaman ini"));
        });
    }

    // ---- cari di halaman ----

    private LinearLayout findBar() {
        LinearLayout l = Ui.row(this);
        l.setPadding(Ui.dp(8), Ui.dp(4), 0, Ui.dp(4));
        findText = field(Core.tr("Cari di halaman"), q -> {
            if (cur != null && cur.web != null) cur.web.findAllAsync(q);
            if (q.isEmpty()) findCount.setText("");
        });
        findText.setImeOptions(EditorInfo.IME_ACTION_SEARCH);
        l.addView(findText, Ui.size(0, Ui.FILL, 1));
        findCount = Ui.label(this, "", 13, Ui.dim);
        l.addView(findCount, Ui.size(Ui.WRAP, Ui.WRAP, 8, 0, 4, 0));
        l.addView(Ui.button(this, R.drawable.ic_up, Core.tr("Sebelumnya"), () -> next(false)), Ui.size(Ui.dp(44), Ui.FILL, 0));
        l.addView(Ui.button(this, R.drawable.ic_down, Core.tr("Berikutnya"), () -> next(true)), Ui.size(Ui.dp(44), Ui.FILL, 0));
        l.addView(Ui.button(this, R.drawable.ic_close, Core.tr("Tutup"), this::closeFind), Ui.size(Ui.dp(44), Ui.FILL, 0));
        l.setVisibility(View.GONE);
        return l;
    }

    private void next(boolean down) {
        if (cur.web != null) cur.web.findNext(down);
    }

    private void openFind() {
        findBar.setVisibility(View.VISIBLE);
        findText.setText("");
        keyboard(findText);
    }

    private void closeFind() {
        if (findBar.getVisibility() != View.VISIBLE) return;
        findBar.setVisibility(View.GONE);
        keyboard(null);
        for (Tab t : tabs) if (t.web != null) t.web.clearMatches();
    }

    void found(int i, int n) {
        findCount.setText(findText.getText().length() == 0 ? "" : (n == 0 ? 0 : i + 1) + "/" + n);
    }

    // ---- tautan dan berkas ----

    /** Tahan pada tautan atau gambar. False berarti biarkan mesin web memilih teks. */
    boolean linkMenu(Tab t) {
        WebView.HitTestResult h = t.web.getHitTestResult();
        int k = h.getType();
        boolean pic = k == WebView.HitTestResult.IMAGE_TYPE || k == WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE;
        if (!pic && k != WebView.HitTestResult.SRC_ANCHOR_TYPE) return false;
        String src = pic ? h.getExtra() : null;
        if (k == WebView.HitTestResult.IMAGE_TYPE) {
            linkMenu(t, null, src);
            return true;
        }
        Handler got = new Handler(Looper.getMainLooper(), m -> {
            linkMenu(t, m.getData().getString("url"), src);
            return true;
        });
        t.web.requestFocusNodeHref(got.obtainMessage());
        return true;
    }

    private void linkMenu(Tab t, String link, String src) {
        List<String> names = new ArrayList<>();
        List<Runnable> runs = new ArrayList<>();
        if (link != null && link.startsWith("http")) {
            names.add(Core.tr("Buka di tab baru"));
            runs.add(() -> background(link, t.priv));
            if (t.group == 0) {
                names.add(Core.tr("Buka di tab baru dalam grup"));
                runs.add(() -> {
                    join(new ArrayList<>(), t);
                    background(link, t.priv);
                });
            }
            if (!t.priv) {
                names.add(Core.tr("Buka di tab privat"));
                runs.add(() -> background(link, true));
            }
            names.add(Core.tr("Unduh tautan"));
            runs.add(() -> download(link, t.web.getSettings().getUserAgentString(), null, null, t.priv));
        }
        if (link != null) {
            names.add(Core.tr("Salin tautan"));
            runs.add(() -> getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("", link)));
            names.add(Core.tr("Bagikan tautan"));
            runs.add(() -> share(link));
        }
        if (src != null) {
            if (src.startsWith("http")) {
                names.add(Core.tr("Buka gambar di tab baru"));
                runs.add(() -> background(src, t.priv));
            }
            names.add(Core.tr("Unduh gambar"));
            runs.add(() -> download(src, t.web.getSettings().getUserAgentString(), null, null, t.priv));
        }
        if (names.isEmpty()) return;
        new AlertDialog.Builder(this).setTitle(link != null ? shown(link) : src.startsWith("data:") ? null : shown(src))
            .setItems(names.toArray(new String[0]), (d, i) -> runs.get(i).run()).show();
    }

    void share(String url) {
        start(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url), null));
    }

    private boolean start(Intent i) {
        try {
            startActivity(i);
            return true;
        } catch (ActivityNotFoundException | SecurityException e) {
            toast(Core.tr("Tidak ada aplikasi yang bisa membukanya"));
            return false;
        }
    }

    /** Alamat yang bukan halaman web: tel:, mailto:, market:, intent:, dan sejenisnya. */
    void outside(Tab t, String url) {
        Intent i;
        try {
            i = url.startsWith("intent:") ? Intent.parseUri(url, Intent.URI_INTENT_SCHEME) : new Intent(Intent.ACTION_VIEW, Uri.parse(url));
        } catch (java.net.URISyntaxException e) {
            return;
        }
        String scheme = String.valueOf(i.getScheme());
        if (Set.of("file", "content", "javascript").contains(scheme.toLowerCase())) return;
        // Halaman web tidak boleh menunjuk bagian dalam aplikasi, atau menitipkan izin berkas.
        String back = i.getStringExtra("browser_fallback_url");
        i.addCategory(Intent.CATEGORY_BROWSABLE);
        i.setComponent(null);
        i.setSelector(null);
        i.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        Runnable go = () -> {
            try {
                startActivity(i);
            } catch (ActivityNotFoundException | SecurityException e) {
                if (back != null && back.startsWith("http") && t.web != null) t.web.loadUrl(back);
                else toast(Core.tr("Tidak ada aplikasi yang bisa membukanya"));
            }
        };
        if (t.priv) confirm(Core.tr("Buka di aplikasi lain? Aktivitasmu di sana tidak lagi privat."), Core.tr("Buka"), go);
        else go.run();
    }

    void download(String url, String agent, String disp, String mime, boolean priv) {
        if (url.startsWith("data:")) {
            saveData(url);
            return;
        }
        if (!url.startsWith("http")) {
            toast(Core.tr("Berkas ini tidak bisa diunduh"));
            return;
        }
        String name = URLUtil.guessFileName(url, disp, mime);
        DownloadManager.Request r = new DownloadManager.Request(Uri.parse(url));
        String cookie = Tab.cookies(priv).getCookie(url);
        if (cookie != null) r.addRequestHeader("Cookie", cookie);
        r.addRequestHeader("User-Agent", agent);
        if (cur != null && cur.url.startsWith("http")) r.addRequestHeader("Referer", cur.url);
        r.setMimeType(mime);
        r.setTitle(name);
        r.setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED);
        r.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name);
        getSystemService(DownloadManager.class).enqueue(r);
        toast(Core.trf("Mengunduh {}", name));
    }

    /** Berkas yang isinya ada di alamatnya sendiri, misalnya gambar hasil pencarian. */
    private void saveData(String url) {
        int comma = url.indexOf(',');
        if (comma < 0) return;
        String head = url.substring(5, comma), mime = head.split(";")[0], ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime);
        String name = "madify-" + System.currentTimeMillis() + (ext == null ? "" : "." + ext);
        disk.execute(() -> {
            boolean ok = false;
            try {
                byte[] raw = head.endsWith(";base64") ? android.util.Base64.decode(Uri.decode(url.substring(comma + 1)), 0) : Uri.decode(url.substring(comma + 1)).getBytes();
                android.content.ContentValues v = new android.content.ContentValues();
                v.put("_display_name", name);
                v.put("mime_type", mime);
                Uri to = getContentResolver().insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
                try (java.io.OutputStream o = getContentResolver().openOutputStream(to)) {
                    o.write(raw);
                }
                ok = true;
            } catch (IOException | RuntimeException e) {
                android.util.Log.w("madify", "data:", e);
            }
            boolean done = ok;
            runOnUiThread(() -> toast(done ? Core.trf("{} disimpan di Unduhan", name) : Core.tr("Berkas ini tidak bisa diunduh")));
        });
    }

    boolean pickFile(ValueCallback<Uri[]> done, WebChromeClient.FileChooserParams p) {
        if (picking != null) picking.onReceiveValue(null);
        picking = done;
        Intent i = p.createIntent();
        i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, p.getMode() == WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE);
        try {
            startActivityForResult(i, FILE);
            return true;
        } catch (ActivityNotFoundException e) {
            picking = null;
            return false;
        }
    }

    @Override
    protected void onActivityResult(int code, int result, Intent i) {
        super.onActivityResult(code, result, i);
        if (code == ROLE && page != null) Pages.settings(this);
        if (code != FILE || picking == null) return;
        Uri[] got = null;
        if (result == RESULT_OK && i != null) {
            ClipData c = i.getClipData();
            if (c != null) {
                got = new Uri[c.getItemCount()];
                for (int n = 0; n < got.length; n++) got[n] = c.getItemAt(n).getUri();
            } else if (i.getData() != null) {
                got = new Uri[] {i.getData()};
            }
        }
        // Jangan sampai situs mengunggah berkas milik Madify sendiri.
        if (got != null) for (Uri u : got) if (!"content".equals(u.getScheme())) got = null;
        picking.onReceiveValue(got);
        picking = null;
    }

    // ---- izin situs ----

    void askMedia(PermissionRequest r) {
        List<String> need = new ArrayList<>(), give = new ArrayList<>();
        for (String s : r.getResources()) {
            switch (s) {
                case PermissionRequest.RESOURCE_VIDEO_CAPTURE -> need.add(Manifest.permission.CAMERA);
                case PermissionRequest.RESOURCE_AUDIO_CAPTURE -> need.add(Manifest.permission.RECORD_AUDIO);
                case PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID -> { }
                default -> {
                    continue;
                }
            }
            give.add(s);
        }
        if (give.isEmpty()) {
            r.deny();
        } else if (need.isEmpty()) {
            r.grant(give.toArray(new String[0])); // pemutar video berlisensi
        } else {
            permit(Core.trf("{} ingin memakai kamera atau mikrofon", r.getOrigin().getHost()), need, ok -> {
                if (ok) r.grant(give.toArray(new String[0]));
                else r.deny();
            });
        }
    }

    void askPlace(String origin, GeolocationPermissions.Callback done) {
        permit(Core.trf("{} ingin mengetahui lokasimu", shown(origin)),
            List.of(Manifest.permission.ACCESS_COARSE_LOCATION, Manifest.permission.ACCESS_FINE_LOCATION), ok -> done.invoke(origin, ok, false));
    }

    /** Tanya untuk situsnya dulu, lalu izin Android bila belum ada. */
    private void permit(String text, List<String> need, Consumer<Boolean> done) {
        boolean[] yes = {false};
        new AlertDialog.Builder(this).setMessage(text)
            .setPositiveButton(Core.tr("Izinkan"), (d, i) -> yes[0] = true)
            .setNegativeButton(Core.tr("Tolak"), null)
            .setOnDismissListener(d -> {
                if (!yes[0]) {
                    done.accept(false);
                } else if (need.stream().allMatch(p -> checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED)) {
                    done.accept(true);
                } else {
                    if (asked != null) asked.accept(false);
                    asked = done;
                    requestPermissions(need.toArray(new String[0]), ASK);
                }
            }).show();
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] got) {
        super.onRequestPermissionsResult(code, names, got);
        if (code != ASK || asked == null) return;
        boolean ok = got.length > 0;
        for (int i = 0; i < got.length; i++) {
            // Lokasi perkiraan saja sudah cukup.
            if (got[i] != PackageManager.PERMISSION_GRANTED && !names[i].equals(Manifest.permission.ACCESS_FINE_LOCATION)) ok = false;
        }
        Consumer<Boolean> done = asked;
        asked = null;
        done.accept(ok);
    }

    void login(HttpAuthHandler h, String host) {
        LinearLayout l = Ui.column(this);
        EditText user = field(Core.tr("Nama"), null), pass = field(Core.tr("Kata sandi"), null);
        pass.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        l.addView(user, Ui.size(Ui.FILL, Ui.dp(46), 0, 0, 0, 10));
        l.addView(pass, Ui.size(Ui.FILL, Ui.dp(46), 0));
        boolean[] yes = {false};
        ask(host, l, Core.tr("Masuk"), () -> {
            yes[0] = true;
            h.proceed(user.getText().toString(), pass.getText().toString());
        }).setOnDismissListener(d -> {
            if (!yes[0]) h.cancel();
        });
    }

    // ---- video layar penuh ----

    void full(View v, WebChromeClient.CustomViewCallback done) {
        if (custom != null) {
            done.onCustomViewHidden();
            return;
        }
        custom = v;
        customDone = done;
        v.setBackgroundColor(Color.BLACK);
        root.addView(v);
        // Tertutup video, jadi jangan sampai masih terbaca TalkBack; ukurannya tetap supaya halaman tidak bergeser.
        for (View x : new View[] {top, stripBox, bottom}) if (x.getVisibility() == View.VISIBLE) x.setVisibility(View.INVISIBLE);
        WindowInsetsController c = getWindow().getInsetsController();
        c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
        c.hide(WindowInsets.Type.systemBars());
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        // Ikut memutar layar walau rotasi otomatis dikunci.
        setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_SENSOR);
        root.requestApplyInsets();
    }

    void unfull() {
        if (custom == null) return;
        root.removeView(custom);
        custom = null;
        for (View x : new View[] {top, stripBox, bottom}) if (x.getVisibility() == View.INVISIBLE) x.setVisibility(View.VISIBLE);
        customDone.onCustomViewHidden();
        customDone = null;
        getWindow().getInsetsController().show(WindowInsets.Type.systemBars());
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
        root.requestApplyInsets();
    }

    // ---- pengaturan ----

    boolean isDefault() {
        return getSystemService(RoleManager.class).isRoleHeld(RoleManager.ROLE_BROWSER);
    }

    void makeDefault() {
        try {
            startActivityForResult(getSystemService(RoleManager.class).createRequestRoleIntent(RoleManager.ROLE_BROWSER), ROLE);
        } catch (ActivityNotFoundException e) {
            start(new Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS));
        }
    }

    String version() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (PackageManager.NameNotFoundException e) {
            throw new IllegalStateException(e);
        }
    }

    void forget() {
        Core.ask("forget");
        icons.clear();
        disk.execute(() -> {
            File[] all = new File(getFilesDir(), "ikon").listFiles();
            if (all != null) for (File f : all) f.delete();
        });
        toast(Core.tr("Riwayat dihapus"));
    }

    void wipe() {
        CookieManager.getInstance().removeAllCookies(null);
        WebStorage.getInstance().deleteAllData();
        GeolocationPermissions.getInstance().clearAll();
        WebView w = new WebView(this);
        w.clearCache(true);
        w.destroy();
        for (Tab t : tabs) if (!t.priv) t.sleep();
        show();
        toast(Core.tr("Cookie, cache, dan data situs dihapus."));
    }

    // ---- pesan ----

    void toast(String s) {
        Toast.makeText(this, s, Toast.LENGTH_SHORT).show();
    }

    void confirm(String text, String yes, Runnable run) {
        new AlertDialog.Builder(this).setMessage(text).setPositiveButton(yes, (d, i) -> run.run()).setNegativeButton(Core.tr("Batal"), null).show();
    }

    private AlertDialog ask(String title, View v, String yes, Runnable run) {
        FrameLayout f = new FrameLayout(this);
        f.setPadding(Ui.dp(22), Ui.dp(14), Ui.dp(22), 0);
        f.addView(v);
        return new AlertDialog.Builder(this).setTitle(title).setView(f).setPositiveButton(yes, (d, i) -> run.run()).setNegativeButton(Core.tr("Batal"), null).show();
    }

    @SuppressLint("RtlHardcoded")
    private void snack(String text, String act, Runnable run) {
        hideSnack();
        LinearLayout l = Ui.row(this);
        l.setBackground(Ui.box(Ui.dark ? 0xffecebee : 0xff232228, 14));
        l.setElevation(Ui.dp(6));
        l.addView(Ui.line(this, text, 14.5f, Ui.dark ? 0xff231f2a : 0xfff5f3f8), Ui.size(0, Ui.WRAP, 18, 0, 8, 0));
        ((LinearLayout.LayoutParams) l.getChildAt(0).getLayoutParams()).weight = 1;
        TextView b = Ui.label(this, act, 14.5f, Ui.dark ? 0xffc2304a : 0xffffa63a);
        b.setTypeface(android.graphics.Typeface.DEFAULT_BOLD);
        b.setGravity(Gravity.CENTER);
        b.setPadding(Ui.dp(16), 0, Ui.dp(18), 0);
        b.setOnClickListener(v -> run.run());
        l.addView(b, Ui.size(Ui.WRAP, Ui.FILL, 0));
        FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(Ui.FILL, Ui.dp(50), Gravity.BOTTOM);
        p.setMargins(Ui.dp(12), 0, Ui.dp(12), Ui.dp(switcher != null ? 130 : 66));
        snack = l;
        root.addView(l, p);
    }

    private void hideSnack() {
        if (snack != null) root.removeView(snack);
        snack = null;
    }
}

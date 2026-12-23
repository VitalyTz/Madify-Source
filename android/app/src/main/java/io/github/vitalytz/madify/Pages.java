package io.github.vitalytz.madify;

import android.annotation.SuppressLint;
import android.app.AlertDialog;
import android.app.UiModeManager;
import android.text.format.DateUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.BaseAdapter;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.ScrollView;
import android.widget.Switch;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.function.Consumer;
import java.util.function.IntConsumer;

/** Halaman bawaan: bookmark, riwayat, dan pengaturan. */
final class Pages {
    private Pages() {}

    private static LinearLayout frame(MainActivity main, String title, View end) {
        LinearLayout box = Ui.column(main);
        box.setBackgroundColor(Ui.page);
        box.setClickable(true);
        LinearLayout head = Ui.row(main);
        head.setPadding(Ui.dp(4), Ui.dp(4), Ui.dp(12), Ui.dp(4));
        head.addView(Ui.button(main, R.drawable.ic_back, Core.tr("Kembali"), main::closePage), Ui.size(Ui.dp(48), Ui.dp(48), 0));
        TextView t = Ui.line(main, title, 21, Ui.text);
        t.setPadding(Ui.dp(8), 0, 0, 0);
        head.addView(t, Ui.size(0, Ui.WRAP, 1));
        if (end != null) head.addView(end, Ui.size(Ui.WRAP, Ui.dp(48), 0));
        box.addView(head, Ui.size(Ui.FILL, Ui.dp(56), 0));
        return box;
    }

    /** Satu baris situs: logo, judul, keterangan, dan tombol hapus bila ada. */
    static View site(MainActivity main, String url, String title, String more, Runnable del) {
        LinearLayout row = Ui.row(main);
        row.setPadding(Ui.dp(18), Ui.dp(9), Ui.dp(6), Ui.dp(9));
        ImageView logo = new ImageView(main);
        String host = Core.host(url);
        Ui.site(logo, main.icon(host), host);
        row.addView(logo, Ui.size(Ui.dp(26), Ui.dp(26), 0, 0, 16, 0));
        LinearLayout words = Ui.column(main);
        words.addView(Ui.line(main, title.isEmpty() ? url : title, 15.5f, Ui.text));
        words.addView(Ui.line(main, more, 12.5f, Ui.dim));
        row.addView(words, Ui.size(0, Ui.WRAP, 1));
        if (del != null) {
            ImageView x = Ui.button(main, R.drawable.ic_close, Core.tr("Hapus"), del);
            x.setImageTintList(android.content.res.ColorStateList.valueOf(Ui.dim));
            x.setFocusable(false);
            row.addView(x, Ui.size(Ui.dp(44), Ui.dp(44), 0));
        }
        return row;
    }

    @SuppressLint("ViewConstructor")
    static final class Sites extends BaseAdapter {
        JSONArray all = new JSONArray();
        private final MainActivity main;
        private final Consumer<JSONObject> del;

        Sites(MainActivity main, Consumer<JSONObject> del) {
            this.main = main;
            this.del = del;
        }

        @Override public int getCount() { return all.length(); }
        @Override public JSONObject getItem(int i) { return all.optJSONObject(i); }
        @Override public long getItemId(int i) { return i; }

        @Override
        public View getView(int i, View old, ViewGroup parent) {
            JSONObject o = getItem(i);
            String url = o.optString("url"), more = url;
            if (o.has("time")) more = DateUtils.getRelativeTimeSpanString(o.optLong("time") * 1000) + "  ·  " + Core.host(url);
            return site(main, url, o.optString("title"), more, del == null ? null : () -> del.accept(o));
        }
    }

    private static void list(MainActivity main, LinearLayout box, Sites sites, String none) {
        FrameLayout body = new FrameLayout(main);
        TextView empty = Ui.label(main, none, 15, Ui.dim);
        empty.setGravity(Gravity.CENTER);
        empty.setPadding(Ui.dp(40), 0, Ui.dp(40), 0);
        body.addView(empty);
        ListView l = new ListView(main);
        l.setDivider(null);
        l.setEmptyView(empty);
        l.setAdapter(sites);
        l.setOnItemClickListener((p, v, i, id) -> main.open(sites.getItem(i).optString("url")));
        l.setOnItemLongClickListener((p, v, i, id) -> {
            String u = sites.getItem(i).optString("url");
            Ui.pop(v,
                Core.tr("Buka di tab baru"), (Runnable) () -> main.background(u, false),
                Core.tr("Buka di tab privat"), (Runnable) () -> main.background(u, true),
                Core.tr("Bagikan"), (Runnable) () -> main.share(u));
            return true;
        });
        body.addView(l);
        box.addView(body, Ui.size(Ui.FILL, 0, 1));
        main.page(box);
    }

    static void bookmarks(MainActivity main) {
        Sites[] s = new Sites[1];
        s[0] = new Sites(main, o -> {
            Core.ask("mark", "url", o.optString("url"), "title", "");
            s[0].all = Core.list("marks");
            s[0].notifyDataSetChanged();
            main.refresh();
        });
        s[0].all = Core.list("marks");
        list(main, frame(main, Core.tr("Bookmark"), null), s[0], Core.tr("Belum ada bookmark. Buka situs, lalu ketuk ikon bookmark di menu."));
    }

    static void history(MainActivity main) {
        Sites[] s = new Sites[1];
        EditText[] q = new EditText[1];
        Runnable load = () -> {
            s[0].all = Core.list("history", "q", q[0].getText().toString().trim());
            s[0].notifyDataSetChanged();
        };
        s[0] = new Sites(main, o -> {
            Core.ask("unvisit", "url", o.optString("url"), "time", o.optLong("time"));
            load.run();
        });
        q[0] = main.field(Core.tr("Cari di riwayat"), x -> load.run());
        TextView all = Ui.label(main, Core.tr("Hapus semua"), 14, Ui.accent);
        all.setGravity(Gravity.CENTER);
        all.setOnClickListener(v -> main.confirm(Core.tr("Hapus semua riwayat? Tindakan ini tidak bisa dibatalkan."), Core.tr("Hapus"), () -> {
            main.forget();
            load.run();
        }));
        LinearLayout box = frame(main, Core.tr("Riwayat"), all);
        box.addView(q[0], Ui.size(Ui.FILL, Ui.dp(44), 14, 4, 14, 8));
        load.run();
        list(main, box, s[0], Core.tr("Belum ada riwayat"));
    }

    // ---- pengaturan ----

    private static LinearLayout card(MainActivity main, LinearLayout to, String head) {
        TextView t = Ui.label(main, head, 13.5f, Ui.accent);
        to.addView(t, Ui.size(Ui.WRAP, Ui.WRAP, 28, 18, 28, 8));
        LinearLayout c = Ui.column(main);
        Ui.round(c, 18);
        to.addView(c, Ui.size(Ui.FILL, Ui.WRAP, 14, 0, 14, 0));
        return c;
    }

    private static void row(MainActivity main, LinearLayout card, int icon, String name, String more, View end, Runnable run) {
        LinearLayout r = Ui.row(main);
        r.setMinimumHeight(Ui.dp(64));
        r.setPadding(Ui.dp(18), Ui.dp(10), Ui.dp(16), Ui.dp(10));
        r.setBackground(run == null ? Ui.box(Ui.field, 4) : Ui.tap(Ui.box(Ui.field, 4), 4));
        r.addView(Ui.icon(main, icon, Ui.accent), Ui.size(Ui.dp(24), Ui.dp(24), 0, 0, 20, 0));
        LinearLayout words = Ui.column(main);
        words.addView(Ui.label(main, name, 16, Ui.text));
        if (!more.isEmpty()) words.addView(Ui.label(main, more, 13, Ui.dim));
        r.addView(words, Ui.size(0, Ui.WRAP, 1));
        if (end != null) r.addView(end);
        if (run != null) r.setOnClickListener(v -> run.run());
        card.addView(r, Ui.size(Ui.FILL, Ui.WRAP, 0, card.getChildCount() == 0 ? 0 : 2, 0, 0));
    }

    private static void toggle(MainActivity main, LinearLayout card, int icon, String name, String more, String key) {
        Switch s = new Switch(main);
        s.setChecked(main.set.optBoolean(key));
        s.setClickable(false);
        int[][] on = {{android.R.attr.state_checked}, {}};
        s.setThumbTintList(new android.content.res.ColorStateList(on, new int[] {Ui.accent, Ui.dim}));
        s.setTrackTintList(new android.content.res.ColorStateList(on, new int[] {Ui.accent & 0x66ffffff, Ui.hover}));
        s.setFocusable(false);
        row(main, card, icon, name, more, s, () -> {
            main.change(key, !main.set.optBoolean(key));
            s.setChecked(main.set.optBoolean(key));
        });
    }

    private static String[] words(JSONArray a) {
        String[] s = new String[a.length()];
        for (int i = 0; i < s.length; i++) s[i] = a.optString(i);
        return s;
    }

    static void choose(MainActivity main, String title, String[] names, int now, IntConsumer done) {
        new AlertDialog.Builder(main).setTitle(title).setSingleChoiceItems(names, now, (d, i) -> {
            d.dismiss();
            if (i != now) done.accept(i);
        }).setNegativeButton(Core.tr("Batal"), null).show();
    }

    private static void pick(MainActivity main, LinearLayout card, int icon, String name, String[] all, int now, IntConsumer done) {
        row(main, card, icon, name, all[Math.min(now, all.length - 1)], null, () -> choose(main, name, all, now, i -> {
            done.accept(i);
            settings(main);
        }));
    }

    static int wall(MainActivity main) {
        String w = main.set.optString("wallpaper");
        return w.matches("tema:\\d") ? w.charAt(5) - '0' : 0;
    }

    static void settings(MainActivity main) {
        JSONObject set = main.set, names = (JSONObject) Core.ask("names");
        LinearLayout box = frame(main, Core.tr("Pengaturan"), null), in = Ui.column(main);

        LinearLayout c = card(main, in, Core.tr("Umum"));
        boolean own = main.isDefault();
        row(main, c, R.drawable.ic_globe, Core.tr("Browser default"), Core.tr(own ? "Tautan dari aplikasi lain dibuka di Madify" : "Buka tautan dari aplikasi lain di Madify"),
            own ? null : Ui.label(main, Core.tr("Jadikan default"), 14, Ui.accent), own ? null : main::makeDefault);
        pick(main, c, R.drawable.ic_search, Core.tr("Mesin pencari"), words(names.optJSONArray("engines")), set.optInt("engine"), i -> main.change("engine", i));
        toggle(main, c, R.drawable.ic_restore, Core.tr("Pulihkan tab saat Madify dibuka"), "", "restore");
        pick(main, c, R.drawable.ic_info, Core.tr("Bahasa"), words(names.optJSONArray("langs")), set.optInt("lang"), i -> {
            main.change("lang", i);
            main.build();
        });

        c = card(main, in, Core.tr("Tampilan"));
        String[] modes = {Core.tr("Otomatis"), Core.tr("Gelap"), Core.tr("Terang")};
        pick(main, c, R.drawable.ic_moon, Core.tr("Mode warna"), modes, set.optInt("mode"), i -> {
            main.change("mode", i);
            // Android mengingatnya untuk Madify, lalu memanggil onConfigurationChanged.
            main.getSystemService(UiModeManager.class).setApplicationNightMode(
                new int[] {UiModeManager.MODE_NIGHT_AUTO, UiModeManager.MODE_NIGHT_YES, UiModeManager.MODE_NIGHT_NO}[i]);
        });
        pick(main, c, R.drawable.ic_palette, Core.tr("Tema"), words(names.optJSONArray("themes")), set.optInt("accent"), i -> {
            main.change("accent", i);
            main.build();
        });
        pick(main, c, R.drawable.ic_home, Core.tr("Wallpaper home page"), words(names.optJSONArray("walls")), wall(main), i -> {
            main.change("wallpaper", "tema:" + i);
            main.repaint();
        });

        c = card(main, in, Core.tr("Privasi"));
        toggle(main, c, R.drawable.ic_shield, Core.tr("Blokir iklan dan pelacak"), Core.tr("Permintaan ke situs iklan yang dikenal diblokir"), "adblock");
        row(main, c, R.drawable.ic_history, Core.tr("Hapus riwayat"), "", null,
            () -> main.confirm(Core.tr("Hapus semua riwayat? Tindakan ini tidak bisa dibatalkan."), Core.tr("Hapus"), main::forget));
        row(main, c, R.drawable.ic_trash, Core.tr("Hapus data"), Core.tr("Cookie, cache, dan data situs"), null,
            () -> main.confirm(Core.tr("Hapus semua cookie, cache, dan data situs? Kamu akan keluar dari semua akun di Madify."), Core.tr("Hapus"), main::wipe));

        c = card(main, in, Core.tr("Tentang"));
        android.content.pm.PackageInfo web = android.webkit.WebView.getCurrentWebViewPackage();
        row(main, c, R.drawable.logo, "Madify", Core.trf("Versi {}", main.version()) + "  ·  WebView " + (web == null ? "?" : web.versionName), null, null);
        ((ImageView) ((LinearLayout) c.getChildAt(0)).getChildAt(0)).setImageTintList(null);
        ((ImageView) ((LinearLayout) c.getChildAt(0)).getChildAt(0)).setScaleType(ImageView.ScaleType.FIT_CENTER);

        ScrollView s = new ScrollView(main);
        in.setPadding(0, 0, 0, Ui.dp(24));
        s.addView(in);
        box.addView(s, Ui.size(Ui.FILL, 0, 1));
        main.page(box);
        main.inSettings = true;
    }
}

package io.github.vitalytz.madify;

import android.annotation.SuppressLint;
import android.graphics.Canvas;
import android.text.Editable;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.ViewGroup;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import androidx.recyclerview.widget.GridLayoutManager;
import androidx.recyclerview.widget.ItemTouchHelper;
import androidx.recyclerview.widget.RecyclerView;

import java.util.ArrayList;
import java.util.List;

/**
 * Semua tab sebagai kartu, dengan tata letak Brave: geser kartu untuk menutup, tahan lalu seret untuk
 * memindah, dan lepas di atas kartu lain untuk membuat grup. Kendalinya ada di bawah.
 */
@SuppressLint("ViewConstructor")
final class Switcher extends LinearLayout {
    private final MainActivity main;
    boolean priv;
    /** Grup yang sedang dibuka, atau 0. */
    private int open;
    private String query = "";
    /** Satu kartu: satu tab, atau semua tab dalam satu grup. */
    private final List<List<Tab>> cards = new ArrayList<>();
    private final RecyclerView grid;
    private final LinearLayout head, controls;
    private final TextView empty;
    private final Adapter adapter = new Adapter();

    Switcher(MainActivity main, boolean priv, int group) {
        super(main);
        this.main = main;
        this.priv = priv;
        open = group;
        setOrientation(VERTICAL);
        setBackgroundColor(Ui.page);
        setClickable(true);

        head = Ui.row(main);
        head.setPadding(Ui.dp(4), Ui.dp(4), Ui.dp(4), 0);
        addView(head, Ui.size(Ui.FILL, Ui.dp(56), 0));

        FrameLayout body = new FrameLayout(main);
        empty = Ui.label(main, "", 15, Ui.dim);
        empty.setGravity(Gravity.CENTER);
        empty.setPadding(Ui.dp(40), 0, Ui.dp(40), 0);
        body.addView(empty);
        grid = new RecyclerView(main);
        grid.setLayoutManager(new GridLayoutManager(main, getResources().getConfiguration().screenWidthDp > 560 ? 4 : 2));
        grid.setPadding(Ui.dp(8), Ui.dp(8), Ui.dp(8), Ui.dp(8));
        grid.setClipToPadding(false);
        grid.setAdapter(adapter);
        new ItemTouchHelper(new Touch()).attachToRecyclerView(grid);
        body.addView(grid);
        addView(body, Ui.size(Ui.FILL, 0, 1));

        controls = Ui.row(main);
        addView(controls, Ui.size(Ui.FILL, Ui.dp(52), 10, 6, 10, 6));

        EditText find = new EditText(main);
        find.setHint(Core.tr("Cari di tab kamu"));
        find.setTextSize(15);
        find.setTextColor(Ui.text);
        find.setHintTextColor(Ui.dim);
        find.setSingleLine();
        find.setBackground(Ui.box(Ui.field, 22));
        find.setPadding(Ui.dp(18), 0, Ui.dp(18), 0);
        find.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void onTextChanged(CharSequence s, int a, int b, int c) {}
            @Override
            public void afterTextChanged(Editable s) {
                query = s.toString().trim().toLowerCase();
                fill();
            }
        });
        addView(find, Ui.size(Ui.FILL, Ui.dp(44), 14, 2, 14, 10));

        fill();
        for (int i = 0; i < cards.size(); i++) if (cards.get(i).contains(main.cur)) grid.scrollToPosition(i);
    }

    /** Kembali: tutup grupnya dulu, baru daftar tabnya. */
    boolean back() {
        if (open == 0) return false;
        open = 0;
        fill();
        return true;
    }

    void fill() {
        cards.clear();
        List<Integer> seen = new ArrayList<>();
        for (Tab t : main.tabs) {
            if (t.priv != priv || open != 0 && t.group != open) continue;
            if (!query.isEmpty()) {
                if ((t.label() + " " + t.url).toLowerCase().contains(query)) cards.add(new ArrayList<>(List.of(t)));
            } else if (open == 0 && t.group != 0) {
                int i = seen.indexOf(t.group);
                if (i < 0) {
                    seen.add(t.group);
                    cards.add(new ArrayList<>(List.of(t)));
                } else {
                    for (List<Tab> c : cards) if (c.get(0).group == t.group) c.add(t);
                }
            } else {
                cards.add(new ArrayList<>(List.of(t)));
            }
        }
        if (open != 0 && query.isEmpty() && cards.isEmpty()) {
            open = 0;
            fill();
            return;
        }
        adapter.notifyDataSetChanged();
        empty.setVisibility(cards.isEmpty() ? VISIBLE : GONE);
        empty.setText(Core.tr(!query.isEmpty() ? "Tidak ada tab yang cocok"
            : priv ? "Tab privat tidak menyimpan riwayat. Cookie-nya dihapus setelah semua tab privat ditutup." : "Tidak ada tab yang terbuka"));
        bars();
    }

    private void bars() {
        head.removeAllViews();
        head.setVisibility(open == 0 ? GONE : VISIBLE);
        if (open != 0) {
            int g = open;
            head.addView(Ui.button(main, R.drawable.ic_back, Core.tr("Kembali"), this::back), Ui.size(Ui.dp(48), Ui.dp(48), 0));
            View dot = new View(main);
            dot.setBackground(Ui.box(main.groupColor(g), 7));
            head.addView(dot, Ui.size(Ui.dp(14), Ui.dp(14), 4, 0, 10, 0));
            TextView name = Ui.line(main, main.groupName(g), 18, Ui.text);
            name.setOnClickListener(v -> main.renameGroup(g));
            head.addView(name, Ui.size(0, Ui.WRAP, 1));
            ImageView more = Ui.icon(main, R.drawable.ic_menu, Ui.text);
            more.setContentDescription(Core.tr("Menu"));
            more.setOnClickListener(v -> groupMenu(v, g));
            head.addView(more, Ui.size(Ui.dp(48), Ui.dp(48), 0));
        }

        controls.removeAllViews();
        LinearLayout sides = Ui.row(main);
        sides.setBackground(Ui.box(Ui.field, 16));
        sides.setPadding(Ui.dp(4), Ui.dp(4), Ui.dp(4), Ui.dp(4));
        int n = 0;
        for (Tab t : main.tabs) if (!t.priv) n++;
        FrameLayout normal = new FrameLayout(main);
        normal.addView(Ui.count(main, n, Ui.text), new FrameLayout.LayoutParams(Ui.dp(22), Ui.dp(22), Gravity.CENTER));
        normal.setContentDescription(Core.tr("Tab"));
        side(sides, normal, false);
        ImageView hidden = Ui.icon(main, R.drawable.ic_glasses, Ui.text);
        hidden.setContentDescription(Core.tr("Tab privat"));
        side(sides, hidden, true);
        controls.addView(sides, Ui.size(Ui.dp(104), Ui.dp(48), 0));

        FrameLayout mid = new FrameLayout(main);
        ImageView plus = Ui.icon(main, R.drawable.ic_plus, 0xffffffff);
        plus.setContentDescription(Core.tr(priv ? "Tab privat baru" : "Tab baru"));
        plus.setBackground(Ui.tap(Ui.fire(14), 14));
        plus.setOnClickListener(v -> {
            Tab t = main.add(priv, null);
            if (t == null) return;
            t.group = open;
            main.closeSwitcher(t);
        });
        mid.addView(plus, new FrameLayout.LayoutParams(Ui.dp(48), Ui.dp(48), Gravity.CENTER));
        controls.addView(mid, Ui.size(0, Ui.FILL, 1));

        LinearLayout end = Ui.row(main);
        end.setGravity(Gravity.END | Gravity.CENTER_VERTICAL);
        ImageView more = Ui.icon(main, R.drawable.ic_menu, Ui.text);
        more.setContentDescription(Core.tr("Menu"));
        more.setOnClickListener(v -> Ui.pop(v,
            Core.tr("Tab baru"), (Runnable) () -> main.closeSwitcher(main.add(false, null)),
            Core.tr("Tab privat baru"), (Runnable) () -> main.closeSwitcher(main.add(true, null)),
            Core.tr("Tutup semua tab"), (Runnable) () -> close(side()),
            Core.tr("Pengaturan"), (Runnable) () -> Pages.settings(main)));
        end.addView(more, Ui.size(Ui.dp(48), Ui.dp(48), 0));
        controls.addView(end, Ui.size(Ui.dp(104), Ui.dp(48), 0));
    }

    private List<Tab> side() {
        List<Tab> all = new ArrayList<>();
        for (Tab t : main.tabs) if (t.priv == priv) all.add(t);
        return all;
    }

    private void side(LinearLayout to, View v, boolean p) {
        if (priv == p) v.setBackground(Ui.box(Ui.hover, 12));
        v.setSelected(priv == p);
        v.setOnClickListener(x -> {
            priv = p;
            open = 0;
            fill();
        });
        to.addView(v, Ui.size(0, Ui.FILL, 1));
    }

    private void close(List<Tab> ts) {
        main.close(new ArrayList<>(ts));
        fill();
    }

    private void groupMenu(View at, int g) {
        List<Tab> all = new ArrayList<>();
        for (Tab t : main.tabs) if (t.group == g) all.add(t);
        Ui.pop(at,
            Core.tr("Ganti nama grup"), (Runnable) () -> main.renameGroup(g),
            Core.tr("Bubarkan grup"), (Runnable) () -> {
                for (Tab t : all) t.group = 0;
                open = 0;
                fill();
            },
            Core.tr("Tutup grup"), (Runnable) () -> close(all));
    }

    private void tabMenu(View at, Tab t) {
        List<Object> m = new ArrayList<>();
        if (t.group == 0) {
            m.add(Core.tr("Tambahkan tab ke grup"));
            m.add((Runnable) () -> main.pickGroup(t));
        } else {
            m.add(Core.tr("Keluarkan dari grup"));
            m.add((Runnable) () -> {
                t.group = 0;
                fill();
            });
        }
        if (!t.home) {
            m.add(Core.tr("Bagikan"));
            m.add((Runnable) () -> main.share(t.url));
        }
        m.add(Core.tr("Tutup tab"));
        m.add((Runnable) () -> close(List.of(t)));
        Ui.pop(at, m.toArray());
    }

    // ---- kartu ----

    private static final class Card extends RecyclerView.ViewHolder {
        final LinearLayout box;
        final ImageView logo, x;
        final TextView name;
        final LinearLayout body;

        Card(LinearLayout box, ImageView logo, TextView name, ImageView x, LinearLayout body) {
            super(box);
            this.box = box;
            this.logo = logo;
            this.name = name;
            this.x = x;
            this.body = body;
        }
    }

    private final class Adapter extends RecyclerView.Adapter<Card> {
        @Override
        public int getItemCount() {
            return cards.size();
        }

        @Override
        public Card onCreateViewHolder(ViewGroup parent, int type) {
            LinearLayout box = Ui.column(main);
            box.setPadding(Ui.dp(4), 0, Ui.dp(4), Ui.dp(4));
            LinearLayout top = Ui.row(main);
            ImageView logo = new ImageView(main);
            top.addView(logo, Ui.size(Ui.dp(18), Ui.dp(18), 10, 0, 8, 0));
            TextView name = Ui.line(main, "", 13.5f, Ui.text);
            top.addView(name, Ui.size(0, Ui.WRAP, 1));
            ImageView x = Ui.icon(main, R.drawable.ic_close, Ui.text);
            top.addView(x, Ui.size(Ui.dp(40), Ui.FILL, 0));
            box.addView(top, Ui.size(Ui.FILL, Ui.dp(40), 0));
            LinearLayout body = Ui.column(main);
            Ui.round(body, 16);
            box.addView(body, Ui.size(Ui.FILL, 0, 1));
            GridLayoutManager.LayoutParams p = new GridLayoutManager.LayoutParams(Ui.FILL, Ui.dp(224));
            p.setMargins(Ui.dp(6), Ui.dp(6), Ui.dp(6), Ui.dp(6));
            box.setLayoutParams(p);
            return new Card(box, logo, name, x, body);
        }

        @Override
        public void onBindViewHolder(Card h, int at) {
            List<Tab> ts = cards.get(at);
            Tab t = ts.get(0);
            boolean group = open == 0 && t.group != 0 && query.isEmpty(), on = ts.contains(main.cur);
            int ink = on ? 0xffffffff : Ui.text;
            h.box.setBackground(on ? Ui.fire(20) : Ui.box(Ui.field, 20));
            h.name.setTextColor(ink);
            h.x.setImageTintList(android.content.res.ColorStateList.valueOf(ink));
            h.body.removeAllViews();
            if (group) {
                h.name.setText(main.groupName(t.group));
                h.logo.setImageTintList(null);
                android.graphics.drawable.GradientDrawable dot = Ui.box(main.groupColor(t.group), 9);
                if (on) dot.setStroke(Ui.dp(2), 0xffffffff);
                h.logo.setImageDrawable(dot);
                h.x.setImageResource(R.drawable.ic_menu);
                h.x.setContentDescription(Core.tr("Menu"));
                h.x.setOnClickListener(v -> groupMenu(v, t.group));
                h.body.setBackground(null);
                for (int r = 0; r < 2; r++) {
                    LinearLayout l = Ui.row(main);
                    for (int c = 0; c < 2; c++) {
                        int i = r * 2 + c;
                        FrameLayout cell = new FrameLayout(main);
                        cell.setBackgroundColor(on ? 0x33ffffff : Ui.page);
                        Ui.round(cell, 10);
                        if (i == 3 && ts.size() > 4) {
                            TextView more = Ui.label(main, "+" + (ts.size() - 3), 16, ink);
                            more.setGravity(Gravity.CENTER);
                            cell.addView(more);
                        } else if (i < ts.size()) {
                            preview(cell, ts.get(i));
                        }
                        l.addView(cell, margin(0, Ui.FILL));
                    }
                    h.body.addView(l, Ui.size(Ui.FILL, 0, 1));
                }
                h.box.setOnClickListener(v -> {
                    open = t.group;
                    fill();
                });
                h.box.setContentDescription(main.groupName(t.group));
                return;
            }
            h.name.setText(t.label());
            if (t.home) {
                h.logo.setImageTintList(null);
                h.logo.setImageResource(R.drawable.logo);
            } else {
                Ui.site(h.logo, t.icon != null ? t.icon : main.icon(Core.host(t.url)), Core.host(t.url));
            }
            h.x.setImageResource(R.drawable.ic_close);
            h.x.setContentDescription(Core.tr("Tutup tab"));
            h.x.setOnClickListener(v -> close(List.of(t)));
            h.body.setBackgroundColor(Ui.page);
            FrameLayout cell = new FrameLayout(main);
            preview(cell, t);
            h.body.addView(cell, Ui.size(Ui.FILL, Ui.FILL, 0));
            h.box.setContentDescription(t.label());
            h.box.setOnClickListener(v -> main.closeSwitcher(t));
        }

        private LayoutParams margin(int w, int hgt) {
            LayoutParams p = Ui.size(w, hgt, 1);
            p.setMargins(Ui.dp(2), Ui.dp(2), Ui.dp(2), Ui.dp(2));
            return p;
        }

        private void preview(FrameLayout to, Tab t) {
            if (main.thumb(t) != null) {
                Ui.Thumb v = new Ui.Thumb(main);
                v.set(t.thumb);
                to.addView(v);
                return;
            }
            ImageView v = new ImageView(main);
            if (t.home) v.setImageResource(R.drawable.logo);
            else Ui.site(v, t.icon != null ? t.icon : main.icon(Core.host(t.url)), Core.host(t.url));
            to.addView(v, new FrameLayout.LayoutParams(Ui.dp(40), Ui.dp(40), Gravity.CENTER));
        }
    }

    // ---- geser dan seret ----

    private final class Touch extends ItemTouchHelper.SimpleCallback {
        private RecyclerView.ViewHolder held, over;
        private float far;
        private boolean moved;

        Touch() {
            super(ItemTouchHelper.UP | ItemTouchHelper.DOWN | ItemTouchHelper.LEFT | ItemTouchHelper.RIGHT, ItemTouchHelper.LEFT | ItemTouchHelper.RIGHT);
        }

        /** Bawaannya setengah lebar daftar; kartunya sendiri hanya selebar itu. */
        @Override
        public float getSwipeThreshold(RecyclerView.ViewHolder h) {
            return 0.2f;
        }

        @Override
        public boolean isLongPressDragEnabled() {
            return query.isEmpty();
        }

        @Override
        public boolean onMove(RecyclerView v, RecyclerView.ViewHolder a, RecyclerView.ViewHolder b) {
            int i = a.getBindingAdapterPosition(), j = b.getBindingAdapterPosition();
            if (i < 0 || j < 0) return false;
            cards.add(j, cards.remove(i));
            adapter.notifyItemMoved(i, j);
            return moved = true;
        }

        @Override
        public void onSwiped(RecyclerView.ViewHolder h, int dir) {
            int i = h.getBindingAdapterPosition();
            if (i >= 0) close(cards.get(i));
        }

        @Override
        public void onSelectedChanged(RecyclerView.ViewHolder h, int what) {
            super.onSelectedChanged(h, what);
            if (what == ItemTouchHelper.ACTION_STATE_DRAG) {
                held = h;
                far = 0;
                moved = false;
                h.itemView.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
                h.itemView.setAlpha(0.85f);
            } else if (what == ItemTouchHelper.ACTION_STATE_IDLE && held != null) {
                drop();
            }
        }

        /** Jari dilepas setelah menyeret. */
        private void drop() {
            RecyclerView.ViewHolder from = held, to = over;
            held = over = null;
            from.itemView.setAlpha(1);
            int i = from.getBindingAdapterPosition(), j = to == null ? -1 : to.getBindingAdapterPosition();
            if (moved) order();
            if (to != null) to.itemView.setScaleX(1);
            if (to != null) to.itemView.setScaleY(1);
            if (i >= 0 && j >= 0) {
                main.join(cards.get(i), cards.get(j).get(0));
                grid.post(Switcher.this::fill);
            } else if (!moved && far < Ui.dp(10) && i >= 0) {
                Tab t = cards.get(i).get(0);
                if (open == 0 && t.group != 0) groupMenu(from.itemView, t.group);
                else tabMenu(from.itemView, t);
            }
        }

        private void order() {
            List<Tab> now = new ArrayList<>();
            for (List<Tab> c : cards) now.addAll(c);
            // Isi ulang hanya tempat milik kartu yang tampil; tab lain tetap di urutannya.
            int k = 0;
            for (int i = 0; i < main.tabs.size(); i++) if (now.contains(main.tabs.get(i))) main.tabs.set(i, now.get(k++));
        }

        @Override
        public void onChildDraw(Canvas c, RecyclerView v, RecyclerView.ViewHolder h, float dx, float dy, int what, boolean active) {
            super.onChildDraw(c, v, h, dx, dy, what, active);
            if (what == ItemTouchHelper.ACTION_STATE_SWIPE) h.itemView.setAlpha(1 - Math.min(1, Math.abs(dx) / h.itemView.getWidth()) * 0.7f);
            if (what != ItemTouchHelper.ACTION_STATE_DRAG || !active || h != held) return;
            far = Math.max(far, Math.abs(dx) + Math.abs(dy));
            RecyclerView.ViewHolder hit = null;
            if (open == 0) {
                float x = h.itemView.getLeft() + dx, y = h.itemView.getTop() + dy;
                for (int i = 0; i < v.getChildCount(); i++) {
                    View o = v.getChildAt(i);
                    if (o != h.itemView && Math.abs(o.getLeft() - x) < o.getWidth() * 0.35f && Math.abs(o.getTop() - y) < o.getHeight() * 0.35f) hit = v.getChildViewHolder(o);
                }
            }
            if (hit == over) return;
            if (over != null) over.itemView.animate().scaleX(1).scaleY(1);
            if (hit != null) {
                hit.itemView.animate().scaleX(0.92f).scaleY(0.92f);
                hit.itemView.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
            }
            over = hit;
        }

        @Override
        public void clearView(RecyclerView v, RecyclerView.ViewHolder h) {
            super.clearView(v, h);
            h.itemView.setAlpha(1);
        }
    }
}

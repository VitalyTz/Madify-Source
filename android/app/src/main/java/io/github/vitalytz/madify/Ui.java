package io.github.vitalytz.madify;

import android.app.Activity;
import android.content.Context;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Matrix;
import android.graphics.Outline;
import android.graphics.Paint;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewOutlineProvider;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.PopupMenu;
import android.widget.TextView;

import org.json.JSONObject;

/** Warna, ukuran, dan bagian kecil tampilan. */
final class Ui {
    static final int FILL = ViewGroup.LayoutParams.MATCH_PARENT, WRAP = ViewGroup.LayoutParams.WRAP_CONTENT;
    /** Sama dengan GROUP_COLS di versi desktop. */
    static final int[] GROUPS = {0xffe0263c, 0xffff8a2a, 0xfff2c230, 0xff3ec46d, 0xff3a88ff, 0xff9b6bff};

    static boolean dark;
    static int bar, field, text, dim, hover, page, a, b, accent;
    private static float density;

    private Ui() {}

    static void load(Activity c) {
        density = c.getResources().getDisplayMetrics().density;
        dark = (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        JSONObject l = (JSONObject) Core.ask("look", "dark", dark);
        bar = (int) l.optLong("bar");
        field = (int) l.optLong("field");
        text = (int) l.optLong("text");
        dim = (int) l.optLong("dim");
        hover = (int) l.optLong("hover");
        page = (int) l.optLong("page");
        a = (int) l.optLong("a");
        b = (int) l.optLong("b");
        accent = (int) l.optLong("accent");
    }

    static int dp(float v) {
        return Math.round(v * density);
    }

    static GradientDrawable box(int color, float radius) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(color);
        g.setCornerRadius(dp(radius));
        return g;
    }

    static GradientDrawable fire(float radius) {
        GradientDrawable g = new GradientDrawable(GradientDrawable.Orientation.TL_BR, new int[] {a, b});
        g.setCornerRadius(dp(radius));
        return g;
    }

    static Drawable tap(Drawable back, float radius) {
        return new RippleDrawable(ColorStateList.valueOf(0x30808080), back, box(Color.WHITE, radius));
    }

    static TextView label(Context c, String s, float size, int color) {
        TextView t = new TextView(c);
        t.setText(s);
        t.setTextSize(size);
        t.setTextColor(color);
        return t;
    }

    static TextView line(Context c, String s, float size, int color) {
        TextView t = label(c, s, size, color);
        t.setSingleLine();
        t.setEllipsize(TextUtils.TruncateAt.END);
        return t;
    }

    static ImageView icon(Context c, int res, int color) {
        ImageView v = new ImageView(c);
        v.setImageResource(res);
        v.setScaleType(ImageView.ScaleType.CENTER);
        v.setImageTintList(ColorStateList.valueOf(color));
        return v;
    }

    static ImageView button(Context c, int res, String what, Runnable run) {
        ImageView v = icon(c, res, text);
        v.setContentDescription(what);
        v.setTooltipText(what);
        v.setBackground(tap(null, 24));
        v.setOnClickListener(x -> run.run());
        return v;
    }

    static LinearLayout row(Context c) {
        LinearLayout l = new LinearLayout(c);
        l.setGravity(Gravity.CENTER_VERTICAL);
        return l;
    }

    static LinearLayout column(Context c) {
        LinearLayout l = new LinearLayout(c);
        l.setOrientation(LinearLayout.VERTICAL);
        return l;
    }

    static LinearLayout.LayoutParams size(int w, int h, float weight) {
        return new LinearLayout.LayoutParams(w, h, weight);
    }

    static LinearLayout.LayoutParams size(int w, int h, int left, int top, int right, int bottom) {
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(w, h);
        p.setMargins(dp(left), dp(top), dp(right), dp(bottom));
        return p;
    }

    static void round(View v, float radius) {
        v.setClipToOutline(true);
        v.setOutlineProvider(new ViewOutlineProvider() {
            @Override
            public void getOutline(View x, Outline o) {
                o.setRoundRect(0, 0, x.getWidth(), x.getHeight(), dp(radius));
            }
        });
    }

    /** Menu kecil di dekat tombolnya. Isian: tulisan, tindakan, tulisan, tindakan, ... */
    static void pop(View anchor, Object... items) {
        PopupMenu m = new PopupMenu(anchor.getContext(), anchor, Gravity.END);
        for (int i = 0; i < items.length; i += 2) {
            Runnable run = (Runnable) items[i + 1];
            m.getMenu().add((String) items[i]).setOnMenuItemClickListener(x -> {
                run.run();
                return true;
            });
        }
        m.show();
    }

    /** Logo situs, atau huruf depannya di lingkaran berwarna. */
    static void site(ImageView v, Bitmap logo, String name) {
        v.setImageTintList(null);
        v.setScaleType(ImageView.ScaleType.FIT_CENTER);
        if (logo != null) {
            v.setImageBitmap(logo);
            return;
        }
        int n = dp(32);
        Bitmap m = Bitmap.createBitmap(n, n, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(m);
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setColor(GROUPS[Math.floorMod(name.hashCode(), GROUPS.length)]);
        c.drawCircle(n / 2f, n / 2f, n / 2f, p);
        p.setColor(Color.WHITE);
        p.setTextSize(n * 0.55f);
        p.setTextAlign(Paint.Align.CENTER);
        String s = name.isEmpty() ? "?" : new String(Character.toChars(Character.toUpperCase(name.codePointAt(0))));
        c.drawText(s, n / 2f, n * 0.7f, p);
        v.setImageBitmap(m);
    }

    /** Pratinjau tab: selebar kartunya, dipotong di bawah. */
    static final class Thumb extends View {
        private final Matrix m = new Matrix();
        private final Paint p = new Paint(Paint.FILTER_BITMAP_FLAG);
        private Bitmap pic;

        Thumb(Context c) {
            super(c);
        }

        void set(Bitmap b) {
            pic = b;
            invalidate();
        }

        @Override
        protected void onDraw(Canvas c) {
            if (pic == null) return;
            float k = Math.max((float) getWidth() / pic.getWidth(), (float) getHeight() / pic.getHeight());
            m.setScale(k, k);
            c.drawBitmap(pic, m, p);
        }
    }

    /** Kotak berisi jumlah tab. */
    static TextView count(Context c, int n, int color) {
        TextView t = label(c, n > 99 ? ":D" : String.valueOf(n), 11, color);
        GradientDrawable g = box(0, 5);
        g.setStroke(dp(1.7f), color);
        t.setBackground(g);
        t.setGravity(Gravity.CENTER);
        t.setTypeface(android.graphics.Typeface.DEFAULT_BOLD);
        return t;
    }
}

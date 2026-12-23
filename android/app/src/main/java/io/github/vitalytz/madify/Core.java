package io.github.vitalytz.madify;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import org.json.JSONTokener;

/** Pintu ke inti Rust (android/core). */
final class Core {
    static {
        System.loadLibrary("madify");
    }

    private Core() {}

    static native void open(String dir);
    static native String call(String cmd, String json);
    static native String tr(String key);
    static native boolean blocked(String url);
    static native int[] paint(int scene, int hour, int w, int h);

    static String trf(String key, Object... args) {
        String s = tr(key);
        for (Object a : args) {
            int i = s.indexOf("{}");
            s = s.substring(0, i) + a + s.substring(i + 2);
        }
        return s;
    }

    /** Isian: nama, nilai, nama, nilai, ... */
    static JSONObject obj(Object... kv) {
        try {
            JSONObject o = new JSONObject();
            for (int i = 0; i < kv.length; i += 2) o.put((String) kv[i], kv[i + 1]);
            return o;
        } catch (JSONException e) {
            throw new IllegalArgumentException(e);
        }
    }

    /** Hasilnya JSONObject, JSONArray, String, Boolean, atau JSONObject.NULL. */
    static Object ask(String cmd, Object... kv) {
        try {
            return new JSONTokener(call(cmd, obj(kv).toString())).nextValue();
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
    }

    static JSONArray list(String cmd, Object... kv) {
        return ask(cmd, kv) instanceof JSONArray a ? a : new JSONArray();
    }

    static String text(String cmd, Object... kv) {
        return ask(cmd, kv) instanceof String s ? s : "";
    }

    static JSONObject settings(Object... change) {
        return (JSONObject) ask("settings", change);
    }

    static String host(String url) {
        String h = android.net.Uri.parse(url).getHost();
        return h == null ? "" : h.startsWith("www.") ? h.substring(4) : h;
    }
}

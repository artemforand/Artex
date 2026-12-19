package com.pocketnodes;

import android.app.*;
import android.content.*;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.media.MediaPlayer;
import android.media.SoundPool;
import android.os.*;
import java.util.ArrayList;
import java.util.HashMap;
import android.text.*;
import android.text.style.ForegroundColorSpan;
import android.util.TypedValue;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.ByteBuffer;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;
import org.json.JSONArray;
import org.json.JSONObject;

public class MainActivity extends Activity {
    // Реализация — в Rust (libpocketnodes.so, platform/android.rs)
    static native void start(String files, String project);
    static native void size(int w, int h);
    static native void tablet(int smallestWidthDp);
    static native void touch(int action, float x, float y);
    static native void touchId(int id, int action, float x, float y);
    static native void result(char kind, byte[] utf8);
    static native byte[] request();
    static native int state();
    static native boolean copy(ByteBuffer b);
    static native int[] highlight(String code, String vars);
    static native String check(String code);
    static native String preview(String text);
    static native void httpDone(int reqId, int status, String body);
    static boolean started;
    SoundPool soundPool;
    HashMap<String, Integer> soundIds = new HashMap<String, Integer>();
    MediaPlayer musicPlayer;
    String musicPath = "";
    float musicVolume = 1f;

    // Палитра подсветки: индексы совпадают с классами в Rust (lua/syntax.rs)
    static final int[] PALETTE = {
        0xFFABB2BF, 0xFFC678DD, 0xFF98C379, 0xFFD19A66, 0xFF5C6370,
        0xFF56B6C2, 0xFF61AFEF, 0xFFE5C07B, 0xFFF78C6C, 0xFFFF79C6 };

    boolean hasAssetPak() {
        try { getAssets().open("project.pak").close(); return true; }
        catch (IOException e) { return false; }
    }

    boolean isStandalone() {
        if (hasAssetPak()) return true;
        try {
            String[] bundled = getAssets().list("project");
            return bundled != null && bundled.length > 0;
        } catch (IOException e) { return false; }
    }

    void unpackEncryptedPak(File dstDir) throws IOException {
        InputStream in = getAssets().open("project.pak");
        ByteArrayOutputStream baos = new ByteArrayOutputStream();
        byte[] buf = new byte[16384];
        int n;
        while ((n = in.read(buf)) > 0) baos.write(buf, 0, n);
        in.close();
        byte[] raw = baos.toByteArray();
        if (raw.length < 20 || !"ARTXPAK1".equals(new String(raw, 0, 8, "US-ASCII"))) {
            throw new IOException("Неверный формат project.pak");
        }
        byte[] nonce = new byte[12];
        System.arraycopy(raw, 8, nonce, 0, 12);
        byte[] enc = new byte[raw.length - 20];
        System.arraycopy(raw, 20, enc, 0, enc.length);
        byte[] zipBytes = ApkBuilder.xorChaCha20(enc, nonce);
        java.util.zip.ZipInputStream zis = new java.util.zip.ZipInputStream(new ByteArrayInputStream(zipBytes));
        java.util.zip.ZipEntry ze;
        while ((ze = zis.getNextEntry()) != null) {
            if (ze.isDirectory()) continue;
            File out = new File(dstDir, ze.getName());
            out.getParentFile().mkdirs();
            FileOutputStream fos = new FileOutputStream(out);
            while ((n = zis.read(buf)) > 0) fos.write(buf, 0, n);
            fos.close();
            zis.closeEntry();
        }
        zis.close();
    }

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        if (isStandalone()) {
            init();
            return;
        }
        String perm = "android.permission.WRITE_EXTERNAL_STORAGE";
        if (checkSelfPermission(perm) == 0) init();
        else requestPermissions(new String[]{perm}, 1);
    }

    @Override public void onRequestPermissionsResult(int code, String[] p, int[] r) {
        if (r.length > 0 && r[0] == 0) init();
        else { toast("Без доступа к памяти проект не сохранить"); finish(); }
    }

    @Override public void onWindowFocusChanged(boolean focus) {
        super.onWindowFocusChanged(focus);
        if (android.os.Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams a = getWindow().getAttributes();
            a.layoutInDisplayCutoutMode = 1;
            getWindow().setAttributes(a);
        }
        getWindow().getDecorView().setSystemUiVisibility(0x1706);
    }

    void toast(String s) { Toast.makeText(this, s, Toast.LENGTH_LONG).show(); }

    int dp(int v) { return (int) (v * getResources().getDisplayMetrics().density + 0.5f); }

    File project() { return new File(Environment.getExternalStorageDirectory(), "AndStudio/project"); }

    void copyAssetDir(String assetPath, File destDir) throws IOException {
        String[] list = getAssets().list(assetPath);
        if (list == null || list.length == 0) {
            destDir.getParentFile().mkdirs();
            save(getAssets().open(assetPath), destDir);
            return;
        }
        destDir.mkdirs();
        for (String name : list) {
            copyAssetDir(assetPath + "/" + name, new File(destDir, name));
        }
    }

    static void deleteDir(File f) {
        if (f.isDirectory()) {
            File[] list = f.listFiles();
            if (list != null) for (File c : list) deleteDir(c);
        }
        f.delete();
    }

    File resolveProject() throws IOException {
        boolean pak = hasAssetPak();
        String[] bundled = pak ? null : getAssets().list("project");
        if (pak || (bundled != null && bundled.length > 0)) {
            File dst = new File(getFilesDir(), "bundled/project");
            long apkTime = 0;
            try { apkTime = new File(getApplicationInfo().sourceDir).lastModified(); } catch (Exception ignored) { }
            File stamp = new File(dst, ".apk_stamp");
            String curStamp = String.valueOf(apkTime);
            String oldStamp = "";
            if (stamp.exists()) {
                try {
                    byte[] b = new byte[(int) stamp.length()];
                    FileInputStream fis = new FileInputStream(stamp);
                    int r = fis.read(b);
                    fis.close();
                    if (r > 0) oldStamp = new String(b, 0, r, "UTF-8");
                } catch (Exception ignored) { }
            }
            if (!new File(dst, "project.lua").exists() || !curStamp.equals(oldStamp)) {
                deleteDir(dst);
                if (pak) unpackEncryptedPak(dst); else copyAssetDir("project", dst);
                try {
                    FileOutputStream fos = new FileOutputStream(stamp);
                    fos.write(curStamp.getBytes("UTF-8"));
                    fos.close();
                } catch (Exception ignored) { }
            }
            return dst;
        }
        File p = project();
        new File(p, "images").mkdirs();
        File old = new File(getFilesDir(), "project/project.lua");
        File now = new File(p, "project.lua");
        if (old.exists() && !now.exists()) save(new FileInputStream(old), now);
        return p;
    }

    void init() {
        if (!started) {
            System.loadLibrary("pocketnodes");
            tablet(getResources().getConfiguration().smallestScreenWidthDp);
            android.util.DisplayMetrics dm = getResources().getDisplayMetrics();
            float k = Math.min(1f, 1600f / Math.max(dm.widthPixels, dm.heightPixels));
            size(Math.max(1, Math.round(dm.widthPixels * k)), Math.max(1, Math.round(dm.heightPixels * k)));
            File projDir;
            try {
                projDir = resolveProject();
            } catch (IOException e) { toast("Ошибка: " + e.getMessage()); finish(); return; }
            start(getFilesDir().getAbsolutePath(), projDir.getAbsolutePath());
            started = true;
        }
        setContentView(new Screen(this));
    }

    static void save(InputStream in, File f) throws IOException {
        OutputStream out = new FileOutputStream(f);
        byte[] b = new byte[8192];
        for (int n; (n = in.read(b)) > 0;) out.write(b, 0, n);
        in.close(); out.close();
    }

    static void send(char kind, String s) {
        try { result(kind, s.getBytes("UTF-8")); } catch (Throwable e) { }
    }

    static final int DIALOG = android.R.style.Theme_DeviceDefault_Dialog_Alert;

    // ---------- однострочный ввод; live — показывать значение {переменных} ----------
    void editText(String title, String old, boolean live) {
        final EditText field = new EditText(new ContextThemeWrapper(this, DIALOG));
        field.setSingleLine(true);
        field.setText(old);
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(16), dp(4), dp(16), 0);
        box.addView(field);
        if (live) {
            final TextView pv = new TextView(this);
            pv.setTextColor(0xFFFFD34D);
            pv.setTextSize(15);
            pv.setPadding(dp(4), dp(8), dp(4), dp(4));
            pv.setText("→ " + preview(old));
            box.addView(pv);
            field.addTextChangedListener(new TextWatcher() {
                public void beforeTextChanged(CharSequence s, int a, int b, int c) { }
                public void onTextChanged(CharSequence s, int a, int b, int c) { }
                public void afterTextChanged(Editable e) { pv.setText("→ " + preview(e.toString())); }
            });
        }
        AlertDialog d = new AlertDialog.Builder(this, DIALOG).setTitle(title).setView(box)
            .setPositiveButton("OK", new DialogInterface.OnClickListener() {
                public void onClick(DialogInterface x, int w) { send('T', field.getText().toString()); }
            }).setNegativeButton("Отмена", null).create();
        d.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE);
        d.show();
        field.requestFocus();
    }

    // ---------- полноэкранный редактор кода с подсветкой Lua ----------
    TextView chip(String label, int color) {
        TextView t = new TextView(this);
        t.setText(label);
        t.setTextColor(color);
        t.setTypeface(Typeface.MONOSPACE);
        t.setTextSize(15);
        t.setGravity(Gravity.CENTER);
        t.setPadding(dp(12), dp(8), dp(12), dp(8));
        GradientDrawable g = new GradientDrawable();
        g.setColor(0xFF2A2D39);
        g.setCornerRadius(dp(8));
        t.setBackground(g);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.setMargins(dp(3), dp(4), dp(3), dp(4));
        t.setLayoutParams(lp);
        return t;
    }

    static void insert(EditText f, String s, int back) {
        int a = Math.max(f.getSelectionStart(), 0), b = Math.max(f.getSelectionEnd(), 0);
        int lo = Math.min(a, b), hi = Math.max(a, b);
        f.getText().replace(lo, hi, s);
        f.setSelection(lo + s.length() - back);
    }

    HorizontalScrollView strip() {
        HorizontalScrollView h = new HorizontalScrollView(this);
        h.setBackgroundColor(0xFF1D1F27);
        h.setHorizontalScrollBarEnabled(false);
        return h;
    }

    void editCode(String title, String extra, final String old) {
        String[] ex = extra.split(";", -1);
        final boolean lua = ex[0].equals("lua");
        final String vars = ex.length > 1 ? ex[1] : "";
        final Dialog d = new Dialog(this, android.R.style.Theme_Black_NoTitleBar);
        final Handler handler = new Handler(Looper.getMainLooper());

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(0xFF14151A);

        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackgroundColor(0xFF1D1F27);
        bar.setPadding(dp(8), dp(4), dp(8), dp(4));
        TextView cancel = chip("Отмена", 0xFF8B90A0);
        TextView ttl = new TextView(this);
        ttl.setText(title);
        ttl.setTextColor(0xFFE8EAF0);
        ttl.setTextSize(14);
        ttl.setSingleLine(true);
        ttl.setEllipsize(TextUtils.TruncateAt.MIDDLE);
        ttl.setGravity(Gravity.CENTER);
        ttl.setLayoutParams(new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        TextView ok = chip("Сохранить", 0xFFFFFFFF);
        ((GradientDrawable) ok.getBackground()).setColor(0xFF4F8CFF);
        bar.addView(cancel);
        bar.addView(ttl);
        bar.addView(ok);
        root.addView(bar);

        final TextView status = new TextView(this);
        status.setTextSize(12);
        status.setTypeface(Typeface.MONOSPACE);
        status.setPadding(dp(12), dp(4), dp(12), dp(4));
        status.setBackgroundColor(0xFF191B22);
        status.setSingleLine(true);
        status.setEllipsize(TextUtils.TruncateAt.END);
        if (lua) root.addView(status);

        final EditText field = new EditText(this);
        field.setBackgroundColor(0xFF14151A);
        field.setTextColor(PALETTE[0]);
        field.setTypeface(Typeface.MONOSPACE);
        field.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
        field.setGravity(Gravity.TOP | Gravity.START);
        field.setInputType(0x000a0001);
        field.setPadding(dp(12), dp(8), dp(12), dp(8));
        field.setLayoutParams(new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        field.setText(old);
        int at = old.indexOf("\n    \n");
        field.setSelection(at >= 0 ? at + 5 : old.length());
        root.addView(field);

        if (lua && vars.length() > 0) {
            HorizontalScrollView hv = strip();
            LinearLayout row = new LinearLayout(this);
            hv.addView(row);
            for (final String v : vars.split(",")) {
                if (v.length() == 0) continue;
                TextView c = chip(v, PALETTE[8]);
                c.setOnClickListener(new View.OnClickListener() { public void onClick(View x) { insert(field, v, 0); } });
                row.addView(c);
            }
            root.addView(hv);
        }

        HorizontalScrollView sv = strip();
        LinearLayout srow = new LinearLayout(this);
        sv.addView(srow);
        String[] syms = lua
            ? new String[]{"    ", "+=", "-=", "*=", "/=", "==", "~=", "()", "[]", "{}", "\"\"", ".", ":", ",", "=", "#", "<", ">", "_", "..", "end", "then", "local"}
            : new String[]{"    ", "()", "[]", "{}", "\"\"", ".", ",", ":", "=", "#"};
        for (final String s : syms) {
            String label = s.equals("    ") ? "Tab" : s;
            TextView c = chip(label, lua && s.endsWith("=") && s.length() == 2 && !s.equals("==") ? PALETTE[9] : 0xFFE8EAF0);
            final int back = (s.length() == 2 && "()[]{}\"\"".contains(s)) ? 1 : 0;
            c.setOnClickListener(new View.OnClickListener() { public void onClick(View x) { insert(field, s, back); } });
            srow.addView(c);
        }
        root.addView(sv);

        final Runnable hl = new Runnable() {
            public void run() {
                Editable e = field.getText();
                ForegroundColorSpan[] olds = e.getSpans(0, e.length(), ForegroundColorSpan.class);
                for (ForegroundColorSpan s : olds) e.removeSpan(s);
                int[] h = highlight(e.toString(), vars);
                for (int i = 0; i + 2 < h.length; i += 3) {
                    if (h[i + 2] > 0 && h[i + 2] < PALETTE.length && h[i] < h[i + 1] && h[i + 1] <= e.length())
                        e.setSpan(new ForegroundColorSpan(PALETTE[h[i + 2]]), h[i], h[i + 1], Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                }
            }
        };
        final Runnable chk = new Runnable() {
            public void run() {
                String err = check(field.getText().toString());
                status.setText(err == null ? "✓ ошибок нет" : "✗ " + err);
                status.setTextColor(err == null ? 0xFF98C379 : 0xFFE06C75);
            }
        };
        if (lua) {
            field.addTextChangedListener(new TextWatcher() {
                public void beforeTextChanged(CharSequence s, int a, int b, int c) { }
                public void onTextChanged(CharSequence s, int a, int b, int c) { }
                public void afterTextChanged(Editable e) {
                    handler.removeCallbacks(hl);
                    handler.postDelayed(hl, 60);
                    handler.removeCallbacks(chk);
                    handler.postDelayed(chk, 350);
                }
            });
            hl.run();
            chk.run();
        }

        ok.setOnClickListener(new View.OnClickListener() {
            public void onClick(View x) { send('T', field.getText().toString()); d.dismiss(); }
        });
        cancel.setOnClickListener(new View.OnClickListener() {
            public void onClick(View x) { confirmExit(d, field, old); }
        });
        d.setOnKeyListener(new DialogInterface.OnKeyListener() {
            public boolean onKey(DialogInterface di, int code, KeyEvent ev) {
                if (code != KeyEvent.KEYCODE_BACK) return false;
                if (ev.getAction() == KeyEvent.ACTION_UP) confirmExit(d, field, old);
                return true;
            }
        });
        d.setContentView(root);
        d.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE | WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE);
        d.show();
        field.requestFocus();
    }

    void confirmExit(final Dialog d, EditText field, String old) {
        if (field.getText().toString().equals(old)) { d.dismiss(); return; }
        new AlertDialog.Builder(this, DIALOG).setTitle("Выйти без сохранения?")
            .setPositiveButton("Выйти", new DialogInterface.OnClickListener() {
                public void onClick(DialogInterface x, int w) { d.dismiss(); }
            }).setNegativeButton("Остаться", null).show();
    }

    // ---------- выбор картинки ----------
    File current;
    String currentImagesDir = "images";

    void browseFont(final File dir) {
        File[] all = dir.listFiles();
        if (all == null) { toast("Папка недоступна"); return; }
        java.util.Arrays.sort(all);
        final java.util.ArrayList<File> files = new java.util.ArrayList<File>();
        final java.util.ArrayList<String> names = new java.util.ArrayList<String>();
        if (!dir.equals(Environment.getExternalStorageDirectory())) { files.add(dir.getParentFile()); names.add(".."); }
        for (File f : all)
            if (f.isDirectory() && !f.isHidden()) { files.add(f); names.add(f.getName() + "/"); }
        for (File f : all)
            if (f.getName().toLowerCase(java.util.Locale.US).endsWith(".ttf")) { files.add(f); names.add(f.getName()); }
        new AlertDialog.Builder(this, DIALOG).setTitle("Выбор .ttf: " + dir.getName())
            .setItems(names.toArray(new String[0]), new DialogInterface.OnClickListener() {
                public void onClick(DialogInterface d, int i) {
                    File sel = files.get(i);
                    if (sel.isDirectory()) browseFont(sel);
                    else {
                        try {
                            File fontsDir = new File(current, "fonts");
                            fontsDir.mkdirs();
                            String name = sel.getName();
                            File dst = new File(fontsDir, name);
                            if (!sel.equals(dst)) save(new FileInputStream(sel), dst);
                            send('I', "fonts/" + name);
                        } catch (Exception e) { toast("Не удалось открыть шрифт"); }
                    }
                }
            }).setNegativeButton("Отмена", null).show();
    }

    String currentSoundsDir = "sounds";

    void browseSound(final File dir) {
        File[] all = dir.listFiles();
        if (all == null) { toast("Папка недоступна"); return; }
        java.util.Arrays.sort(all);
        final java.util.ArrayList<File> files = new java.util.ArrayList<File>();
        final java.util.ArrayList<String> names = new java.util.ArrayList<String>();
        if (!dir.equals(Environment.getExternalStorageDirectory())) { files.add(dir.getParentFile()); names.add(".."); }
        for (File f : all)
            if (f.isDirectory() && !f.isHidden()) { files.add(f); names.add(f.getName() + "/"); }
        for (File f : all)
            if (f.getName().toLowerCase(java.util.Locale.US).matches(".*\\.(mp3|ogg|wav|m4a|aac|flac)")) { files.add(f); names.add(f.getName()); }
        new AlertDialog.Builder(this, DIALOG).setTitle("Выбор звука: " + dir.getName())
            .setItems(names.toArray(new String[0]), new DialogInterface.OnClickListener() {
                public void onClick(DialogInterface d, int i) {
                    File sel = files.get(i);
                    if (sel.isDirectory()) { browseSound(sel); return; }
                    try {
                        File sounds = new File(current, currentSoundsDir);
                        sounds.mkdirs();
                        File dst = new File(sounds, sel.getName());
                        if (!sel.equals(dst)) save(new FileInputStream(sel), dst);
                        send('I', currentSoundsDir + "/" + sel.getName());
                    } catch (Exception e) { toast("Не удалось открыть звук"); }
                }
            }).setNegativeButton("Отмена", null).show();
    }

    void browse(final File dir) {
        File[] all = dir.listFiles();
        if (all == null) { toast("Папка недоступна"); return; }
        java.util.Arrays.sort(all);
        final java.util.ArrayList<File> files = new java.util.ArrayList<File>();
        final java.util.ArrayList<String> names = new java.util.ArrayList<String>();
        if (!dir.equals(Environment.getExternalStorageDirectory())) { files.add(dir.getParentFile()); names.add(".."); }
        for (File f : all)
            if (f.isDirectory() && !f.isHidden()) { files.add(f); names.add(f.getName() + "/"); }
        for (File f : all)
            if (f.getName().toLowerCase().matches(".*\\.(png|jpg|jpeg|webp|bmp|gif)")) { files.add(f); names.add(f.getName()); }
        new AlertDialog.Builder(this, DIALOG).setTitle(dir.getAbsolutePath())
            .setItems(names.toArray(new String[0]), new DialogInterface.OnClickListener() {
                public void onClick(DialogInterface d, int i) {
                    if (files.get(i).isDirectory()) browse(files.get(i));
                    else load(files.get(i));
                }
            }).setNegativeButton("Отмена", null).show();
    }

    /** Выбор .py файла из памяти телефона: папки + файлы .py, результат — полный путь (как если бы его ввели руками). */
    void browsePy(File dir) {
        if (dir == null || !dir.isDirectory()) dir = Environment.getExternalStorageDirectory();
        final File cur = dir;
        File[] all = cur.listFiles();
        if (all == null) { toast("Папка недоступна"); all = new File[0]; }
        java.util.Arrays.sort(all, new java.util.Comparator<File>() {
            public int compare(File a, File b) { return a.getName().compareToIgnoreCase(b.getName()); }
        });
        final java.util.ArrayList<File> files = new java.util.ArrayList<File>();
        final java.util.ArrayList<String> names = new java.util.ArrayList<String>();
        File root = Environment.getExternalStorageDirectory();
        if (!cur.equals(root) && cur.getParentFile() != null) { files.add(cur.getParentFile()); names.add(".. (вверх)"); }
        for (File f : all)
            if (f.isDirectory() && !f.isHidden()) { files.add(f); names.add(f.getName() + "/"); }
        int pyCount = 0;
        for (File f : all)
            if (f.isFile() && f.getName().toLowerCase(java.util.Locale.US).endsWith(".py")) { files.add(f); names.add(f.getName()); pyCount++; }
        String title = cur.getAbsolutePath() + (pyCount == 0 ? "\n(здесь нет .py файлов)" : "");
        new AlertDialog.Builder(this, DIALOG).setTitle(title)
            .setItems(names.toArray(new String[0]), new DialogInterface.OnClickListener() {
                public void onClick(DialogInterface d, int i) {
                    File sel = files.get(i);
                    if (sel.isDirectory()) browsePy(sel);
                    else send('T', sel.getAbsolutePath());
                }
            })
            .setNeutralButton("Путь...", new DialogInterface.OnClickListener() {
                public void onClick(DialogInterface d, int w) { editText("Путь к .py файлу", cur.getAbsolutePath() + "/", false); }
            })
            .setNegativeButton("Отмена", null).show();
    }

    void load(File src) {
        try {
            BitmapFactory.Options o = new BitmapFactory.Options();
            o.inJustDecodeBounds = true;
            BitmapFactory.decodeFile(src.getPath(), o);
            o.inSampleSize = 1;
            while (Math.max(o.outWidth, o.outHeight) / o.inSampleSize > 4096) o.inSampleSize *= 2;
            File images = new File(current, currentImagesDir);
            images.mkdirs();
            String name = src.getName().replaceAll("\\.[^.]*$", "") + ".png";
            if (!src.getParentFile().equals(images) && new File(images, name).exists())
                name = System.currentTimeMillis() + "_" + name;
            File f = new File(images, name);
            if (src.getName().toLowerCase(java.util.Locale.US).endsWith(".png") && o.inSampleSize == 1) {
                if (!src.equals(f)) save(new FileInputStream(src), f);
            } else {
                o.inJustDecodeBounds = false;
                o.inPreferredConfig = Bitmap.Config.ARGB_8888;
                Bitmap b = BitmapFactory.decodeFile(src.getPath(), o);
                if (b.getConfig() != Bitmap.Config.ARGB_8888) b = b.copy(Bitmap.Config.ARGB_8888, false);
                OutputStream out = new FileOutputStream(f);
                b.compress(Bitmap.CompressFormat.PNG, 100, out);
                out.close();
            }
            send('I', name);
        } catch (Exception e) { toast("Не удалось открыть картинку"); }
    }

    final ArrayList<MediaPlayer> oneShots = new ArrayList<MediaPlayer>();

    void playOneShotMedia(String path) {
        try {
            File f = new File(path);
            if (!f.exists()) return;
            MediaPlayer mp = new MediaPlayer();
            mp.setDataSource(path);
            mp.setLooping(false);
            mp.setOnCompletionListener(new MediaPlayer.OnCompletionListener() {
                public void onCompletion(MediaPlayer p) {
                    oneShots.remove(p);
                    try { p.release(); } catch (Exception ignored) { }
                }
            });
            mp.setOnErrorListener(new MediaPlayer.OnErrorListener() {
                public boolean onError(MediaPlayer p, int what, int extra) {
                    oneShots.remove(p);
                    try { p.release(); } catch (Exception ignored) { }
                    return true;
                }
            });
            mp.prepare();
            oneShots.add(mp);
            mp.start();
        } catch (Exception e) { toast("Ошибка звука: " + e.getMessage()); }
    }

    final HashMap<Integer, String> loadingSoundPaths = new HashMap<>();

    void playSoundFile(String path) {
        try {
            File f = new File(path);
            if (!f.exists()) return;
            if (f.length() > 262144) {
                playOneShotMedia(path);
                return;
            }
            if (soundPool == null) {
                soundPool = new SoundPool.Builder().setMaxStreams(8).build();
                soundPool.setOnLoadCompleteListener(new SoundPool.OnLoadCompleteListener() {
                    public void onLoadComplete(SoundPool sp, int id, int status) {
                        String p = loadingSoundPaths.remove(id);
                        if (status == 0) {
                            sp.play(id, 1f, 1f, 1, 0, 1f);
                        } else if (p != null) {
                            soundIds.remove(p);
                            playOneShotMedia(p);
                        }
                    }
                });
            }
            Integer sid = soundIds.get(path);
            if (sid != null) {
                soundPool.play(sid, 1f, 1f, 1, 0, 1f);
            } else {
                int id = soundPool.load(path, 1);
                soundIds.put(path, id);
                loadingSoundPaths.put(id, path);
            }
        } catch (Exception e) { playOneShotMedia(path); }
    }

    /** Выход из запуска: глушим всё — музыку, короткие звуки (SoundPool) и длинные одноразовые. */
    void stopAllSounds() {
        for (MediaPlayer mp : new ArrayList<MediaPlayer>(oneShots)) {
            try { mp.stop(); } catch (Exception ignored) { }
            try { mp.release(); } catch (Exception ignored) { }
        }
        oneShots.clear();
        if (soundPool != null) { soundPool.release(); soundPool = null; }
        soundIds.clear();
        loadingSoundPaths.clear();
    }

    void handleMusic(String cmd, String volStr, String path) {
        try {
            if (cmd.equals("stopall")) {
                stopAllSounds();
                cmd = "stop";
            }
            if (cmd.equals("stop")) {
                if (musicPlayer != null) {
                    try { musicPlayer.stop(); } catch (Exception ignored) { }
                    musicPlayer.release();
                    musicPlayer = null;
                }
                musicPath = "";
                return;
            }
            float vol = musicVolume;
            try { vol = Math.max(0f, Math.min(1f, Float.parseFloat(volStr))); } catch (Exception ignored) { }
            if (cmd.equals("volume")) {
                musicVolume = vol;
                if (musicPlayer != null) musicPlayer.setVolume(vol, vol);
                return;
            }
            if (cmd.equals("play")) {
                musicVolume = vol;
                if (musicPlayer != null && path.equals(musicPath)) {
                    musicPlayer.setVolume(vol, vol);
                    if (!musicPlayer.isPlaying()) musicPlayer.start();
                    return;
                }
                if (musicPlayer != null) {
                    try { musicPlayer.stop(); } catch (Exception ignored) { }
                    musicPlayer.release();
                    musicPlayer = null;
                }
                if (new File(path).exists()) {
                    MediaPlayer mp = new MediaPlayer();
                    mp.setDataSource(path);
                    mp.setLooping(true);
                    mp.setVolume(vol, vol);
                    mp.prepare();
                    mp.start();
                    musicPlayer = mp;
                    musicPath = path;
                }
            }
        } catch (Exception e) { toast("Ошибка музыки: " + e.getMessage()); }
    }

    void openUrl(String rawUrl) {
        try {
            String u = rawUrl == null ? "" : rawUrl.trim();
            if (u.isEmpty()) return;
            if (!u.startsWith("http://") && !u.startsWith("https://")) u = "https://" + u;
            Intent intent = new Intent(Intent.ACTION_VIEW, android.net.Uri.parse(u));
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            startActivity(intent);
        } catch (Exception e) {
            toast("Не удалось открыть ссылку: " + e.getMessage());
        }
    }

    void handleHttp(String idAndMethod, String contentType, final String urlAndBody) {
        int sep = idAndMethod.indexOf(':');
        final int reqId = sep > 0 ? Integer.parseInt(idAndMethod.substring(0, sep)) : 0;
        final String method = sep > 0 ? idAndMethod.substring(sep + 1) : "GET";
        final String ctype = (contentType == null || contentType.isEmpty()) ? "application/json; charset=utf-8" : contentType;
        int nl = urlAndBody.indexOf('\n');
        final String rawUrl = nl >= 0 ? urlAndBody.substring(0, nl).trim() : urlAndBody.trim();
        final String body = nl >= 0 ? urlAndBody.substring(nl + 1) : "";
        new Thread(new Runnable() {
            public void run() {
                HttpURLConnection conn = null;
                try {
                    String u = rawUrl;
                    if (!u.startsWith("http://") && !u.startsWith("https://")) u = "https://" + u;
                    conn = (HttpURLConnection) new URL(u).openConnection();
                    conn.setConnectTimeout(10000);
                    conn.setReadTimeout(15000);
                    conn.setInstanceFollowRedirects(true);
                    conn.setRequestMethod(method);
                    conn.setRequestProperty("User-Agent", "ARTEX-PocketNodes/1.0");
                    if ("POST".equals(method) || "PUT".equals(method) || "PATCH".equals(method)) {
                        conn.setDoOutput(true);
                        conn.setRequestProperty("Content-Type", ctype);
                        byte[] out = body.getBytes("UTF-8");
                        OutputStream os = conn.getOutputStream();
                        os.write(out);
                        os.flush();
                        os.close();
                    }
                    int code = conn.getResponseCode();
                    InputStream is = (code >= 200 && code < 400) ? conn.getInputStream() : conn.getErrorStream();
                    ByteArrayOutputStream baos = new ByteArrayOutputStream();
                    if (is != null) {
                        byte[] buf = new byte[8192];
                        int n;
                        while ((n = is.read(buf)) > 0) baos.write(buf, 0, n);
                        is.close();
                    }
                    httpDone(reqId, code, new String(baos.toByteArray(), "UTF-8"));
                } catch (Exception e) {
                    httpDone(reqId, 0, "ERR: " + (e.getMessage() != null ? e.getMessage() : e.toString()));
                } finally {
                    if (conn != null) conn.disconnect();
                }
            }
        }).start();
    }

    static final Object pyInstallLock = new Object();
    static volatile String pyError = "";
    static final String PY_REPO = "daylight-00/python-build-standalone-android";
    static final String PY_FALLBACK_TAG = "20261003";
    static final String PY_FALLBACK_VER = "3.14.8";

    /** Сообщение о ходе установки: в журнал бота (если идёт запуск скрипта) или в строку состояния. */
    void pyNote(boolean toLog, String text) {
        if (toLog) botLog(text); else send('Y', "PROG:" + text);
    }

    /** Ссылка на сборку CPython под Android (последний релиз; если GitHub API недоступен — известный релиз). */
    String resolvePythonUrl(String arch) {
        String suffix = arch + "-linux-android-upstream-install_only.tar.gz";
        try {
            String json = readHttpText("https://api.github.com/repos/" + PY_REPO + "/releases/latest");
            JSONArray assets = new JSONObject(json).getJSONArray("assets");
            for (int i = 0; i < assets.length(); i++) {
                JSONObject a = assets.getJSONObject(i);
                String name = a.optString("name");
                if (name.startsWith("cpython-") && name.endsWith(suffix)) return a.getString("browser_download_url");
            }
        } catch (Throwable ignored) { }
        return "https://github.com/" + PY_REPO + "/releases/download/" + PY_FALLBACK_TAG + "/cpython-" + PY_FALLBACK_VER
            + "%2B" + PY_FALLBACK_TAG + "-" + suffix;
    }

    /**
     * Рабочий Python для Android. Если его нет — скачивает и ставит сам (один раз, ~23 МБ).
     * null — не получилось, причина в pyError.
     */
    File ensurePython(boolean toLog) {
        synchronized (pyInstallLock) {
            File have = findPython();
            if (have != null && pythonCheck(have) == null) return have;
            String abi = Build.SUPPORTED_ABIS != null && Build.SUPPORTED_ABIS.length > 0 ? Build.SUPPORTED_ABIS[0] : "arm64-v8a";
            String arch = abi.contains("arm64") ? "aarch64" : (abi.contains("x86_64") ? "x86_64" : null);
            if (arch == null) {
                pyError = "Для процессора " + abi + " нет готовой сборки Python (нужен 64-битный)";
                return null;
            }
            try {
                File pyDir = new File(getFilesDir(), "python");
                pyDir.mkdirs();
                deleteTree(new File(pyDir, "python")); // остатки прошлой неудачной установки
                new File(pyDir, "INSTALLED").delete();
                pyNote(toLog, "Python не найден — скачиваю автоматически (около 23 МБ)...");
                String url = resolvePythonUrl(arch);
                File out = new File(pyDir, "python_runtime.tar.gz");
                downloadWithProgress(url, out, "Python", toLog);
                pyNote(toLog, "Распаковываю Python...");
                ProcessBuilder tb = new ProcessBuilder("tar", "-xzf", out.getAbsolutePath(), "-C", pyDir.getAbsolutePath());
                tb.redirectErrorStream(true);
                java.lang.Process p = tb.start();
                InputStream tin = p.getInputStream();
                ByteArrayOutputStream tlog = new ByteArrayOutputStream();
                byte[] sink = new byte[4096];
                int tn;
                while ((tn = tin.read(sink)) > 0) { if (tlog.size() < 600) tlog.write(sink, 0, tn); }
                int rc = p.waitFor();
                out.delete();
                File py = findPython();
                if (rc != 0 || py == null) {
                    pyError = "Не удалось распаковать Python" + (tlog.size() > 0 ? ": " + new String(tlog.toByteArray(), "UTF-8").trim() : "");
                    return null;
                }
                String bad = pythonCheck(py);
                if (bad != null) {
                    pyError = "Python скачан, но не запускается на этом телефоне: " + bad;
                    return null;
                }
                FileOutputStream fos = new FileOutputStream(new File(pyDir, "INSTALLED"));
                fos.write(url.getBytes("UTF-8"));
                fos.close();
                pyNote(toLog, "Python установлен");
                return py;
            } catch (Throwable e) {
                pyError = "Не удалось скачать Python: " + (e.getMessage() != null ? e.getMessage() : e.toString());
                return null;
            }
        }
    }

    static void deleteTree(File f) {
        if (f == null || !f.exists()) return;
        File[] kids = f.isDirectory() ? f.listFiles() : null;
        if (kids != null) for (int i = 0; i < kids.length; i++) deleteTree(kids[i]);
        f.delete();
    }

    HttpURLConnection openHttpConn(String urlStr) throws IOException {
        String cur = urlStr;
        for (int i = 0; i < 6; i++) {
            HttpURLConnection conn = (HttpURLConnection) new URL(cur).openConnection();
            conn.setInstanceFollowRedirects(false);
            conn.setConnectTimeout(15000);
            conn.setReadTimeout(60000);
            conn.setRequestProperty("User-Agent", "PocketNode/2.0");
            int code = conn.getResponseCode();
            if (code == 301 || code == 302 || code == 303 || code == 307 || code == 308) {
                String loc = conn.getHeaderField("Location");
                conn.disconnect();
                if (loc == null || loc.isEmpty()) throw new IOException("Empty redirect");
                cur = loc;
                continue;
            }
            if (code < 200 || code >= 300) {
                conn.disconnect();
                throw new IOException("HTTP " + code);
            }
            return conn;
        }
        throw new IOException("Too many redirects");
    }

    InputStream openHttpStream(String urlStr) throws IOException {
        return openHttpConn(urlStr).getInputStream();
    }

    void downloadWithProgress(String urlStr, File out, String label) throws IOException {
        downloadWithProgress(urlStr, out, label, false);
    }

    void downloadWithProgress(String urlStr, File out, String label, boolean toLog) throws IOException {
        HttpURLConnection conn = openHttpConn(urlStr);
        int lastStep = -1;
        long total = conn.getContentLength();
        InputStream in = conn.getInputStream();
        OutputStream os = new FileOutputStream(out);
        byte[] buf = new byte[16384];
        long done = 0;
        long lastTs = 0;
        int n;
        while ((n = in.read(buf)) > 0) {
            os.write(buf, 0, n);
            done += n;
            long now = System.currentTimeMillis();
            if (toLog && total > 0) {
                int step = (int) (done * 4 / total); // 0, 25, 50, 75, 100 %
                if (step > lastStep && step < 4) {
                    lastStep = step;
                    botLog(label + ": " + (step * 25) + "% (" + String.format(java.util.Locale.US, "%.1f", total / 1048576.0) + " МБ)");
                }
            } else if (now - lastTs >= 180 && !toLog) {
                lastTs = now;
                String mbDone = String.format(java.util.Locale.US, "%.1f", done / 1048576.0);
                if (total > 0) {
                    int pct = (int) Math.min(100, done * 100 / total);
                    String mbTotal = String.format(java.util.Locale.US, "%.1f", total / 1048576.0);
                    send('Y', "PROG:" + label + " " + pct + "% (" + mbDone + "/" + mbTotal + " МБ)");
                } else {
                    send('Y', "PROG:" + label + " " + mbDone + " МБ");
                }
            }
        }
        in.close();
        os.close();
        conn.disconnect();
    }

    String readHttpText(String urlStr) throws IOException {
        InputStream in = openHttpStream(urlStr);
        ByteArrayOutputStream baos = new ByteArrayOutputStream();
        byte[] buf = new byte[16384];
        int n;
        while ((n = in.read(buf)) > 0) baos.write(buf, 0, n);
        in.close();
        return new String(baos.toByteArray(), "UTF-8");
    }

    void unzipSafe(InputStream in, File dstDir) throws IOException {
        dstDir.mkdirs();
        String base = dstDir.getCanonicalPath() + File.separator;
        ZipInputStream zis = new ZipInputStream(new BufferedInputStream(in));
        byte[] buf = new byte[16384];
        ZipEntry ze;
        while ((ze = zis.getNextEntry()) != null) {
            if (ze.isDirectory()) {
                zis.closeEntry();
                continue;
            }
            String name = ze.getName().replace('\\', '/');
            if (name.startsWith("/") || name.contains("../")) {
                zis.closeEntry();
                continue;
            }
            File out = new File(dstDir, name);
            String cp = out.getCanonicalPath();
            if (!cp.startsWith(base)) {
                zis.closeEntry();
                continue;
            }
            File parent = out.getParentFile();
            if (parent != null) parent.mkdirs();
            FileOutputStream fos = new FileOutputStream(out);
            int n;
            while ((n = zis.read(buf)) > 0) fos.write(buf, 0, n);
            fos.close();
            zis.closeEntry();
        }
        zis.close();
    }

    int installPyLibRecursive(String pkg, File libsDir, java.util.HashSet<String> seen, int depth) throws Exception {
        String clean = pkg.trim().toLowerCase().replace('_', '-');
        if (clean.isEmpty() || depth > 4 || seen.contains(clean)) return 0;
        seen.add(clean);
        String meta;
        try {
            meta = readHttpText("https://pypi.org/pypi/" + java.net.URLEncoder.encode(clean, "UTF-8") + "/json");
        } catch (Exception e) {
            return 0;
        }
        JSONObject obj = new JSONObject(meta);
        JSONArray urls = obj.optJSONArray("urls");
        String whlUrl = null;
        if (urls != null) {
            for (int i = 0; i < urls.length(); i++) {
                JSONObject u = urls.getJSONObject(i);
                String fn = u.optString("filename", "");
                String pt = u.optString("packagetype", "");
                if ("bdist_wheel".equals(pt) && fn.endsWith(".whl") && fn.contains("none-any")) {
                    whlUrl = u.optString("url", null);
                    break;
                }
            }
        }
        int installed = 0;
        if (whlUrl != null) {
            send('Y', "PROG:Библиотека: " + clean);
            InputStream in = openHttpStream(whlUrl);
            unzipSafe(in, libsDir);
            installed = 1;
        } else {
            send('Y', "PROG:Пропуск (native): " + clean);
        }
        JSONObject info = obj.optJSONObject("info");
        JSONArray reqs = info != null ? info.optJSONArray("requires_dist") : null;
        if (reqs != null) {
            for (int i = 0; i < reqs.length(); i++) {
                String r = reqs.optString(i, "").trim();
                if (r.isEmpty() || r.contains("extra ==") || r.contains("extra==")) continue;
                String dep = r.split("[;=<>~!\\[\\]()\\s]")[0].trim();
                if (!dep.isEmpty()) {
                    installed += installPyLibRecursive(dep, libsDir, seen, depth + 1);
                }
            }
        }
        return installed;
    }

    int installPyLib(String pkg, File libsDir) throws Exception {
        return installPyLibRecursive(pkg, libsDir, new java.util.HashSet<String>(), 0);
    }

    static volatile boolean botRunning = false;
    static volatile int botGen = 0;
    static volatile boolean uiVisible = true;
    static volatile java.lang.Process pyProc;
    /** Текущий long-poll запрос к Telegram: его закрываем при остановке, чтобы старый поток не жил ещё 15 с. */
    static volatile HttpURLConnection tgConn;
    /** Сколько установок (библиотеки / Python) сейчас идёт: запуск бота ждёт их окончания. */
    static final java.util.concurrent.atomic.AtomicInteger pyJobs = new java.util.concurrent.atomic.AtomicInteger();
    static final java.util.ArrayList<String> botLogBuf = new java.util.ArrayList<String>();
    static PowerManager.WakeLock botWakeLock;
    volatile long botRxBytes = 0;
    volatile long botTxBytes = 0;
    volatile String botTitle = "ARTEX Bot";
    static final int BOT_NOTIF_ID = 4242;
    static final String BOT_CHANNEL_ID = "artex_bot";

    String fmtBytes(long b) {
        if (b < 1024) return b + " Б";
        if (b < 1048576) return String.format(java.util.Locale.US, "%.1f КБ", b / 1024.0);
        return String.format(java.util.Locale.US, "%.2f МБ", b / 1048576.0);
    }

    String botNetText() {
        return "В сети · ↓ " + fmtBytes(botRxBytes) + " ↑ " + fmtBytes(botTxBytes);
    }

    void acquireBotWakeLock() {
        try {
            if (botWakeLock == null) {
                PowerManager pm = (PowerManager) getSystemService(POWER_SERVICE);
                if (pm != null) {
                    botWakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "ARTEX:BotWakeLock");
                }
            }
            if (botWakeLock != null && !botWakeLock.isHeld()) {
                botWakeLock.acquire();
            }
        } catch (Throwable ignored) { }
    }

    void releaseBotWakeLock() {
        try {
            if (botWakeLock != null && botWakeLock.isHeld()) {
                botWakeLock.release();
            }
        } catch (Throwable ignored) { }
    }

    void showBotNotification(String title, String text) {
        if (!botRunning) return; // после «Стоп» поток мог ещё дописывать счётчики — не воскрешаем уведомление
        try {
            NotificationManager nm = (NotificationManager) getSystemService(NOTIFICATION_SERVICE);
            if (nm == null) return;
            nm.notify(BOT_NOTIF_ID, BotService.build(this, title, text));
        } catch (Throwable ignored) { }
    }

    void clearBotNotification() {
        try {
            NotificationManager nm = (NotificationManager) getSystemService(NOTIFICATION_SERVICE);
            if (nm != null) nm.cancel(BOT_NOTIF_ID);
        } catch (Throwable ignored) { }
    }

    String readFileUtf8(File f) throws IOException {
        FileInputStream fis = new FileInputStream(f);
        ByteArrayOutputStream baos = new ByteArrayOutputStream();
        byte[] buf = new byte[8192];
        int n;
        while ((n = fis.read(buf)) > 0) baos.write(buf, 0, n);
        fis.close();
        return new String(baos.toByteArray(), "UTF-8");
    }

    String extractBotToken(String code) {
        java.util.regex.Matcher m = java.util.regex.Pattern.compile("TOKEN\\s*=\\s*['\"]([^'\"]+)['\"]").matcher(code);
        if (m.find()) return m.group(1).trim();
        return "";
    }

    String unescapePyText(String s) {
        return s.replace("\\n", "\n").replace("\\t", "\t");
    }

    HashMap<String, String> parseBotCommands(String code) {
        HashMap<String, String> map = new HashMap<String, String>();
        java.util.regex.Pattern tp = java.util.regex.Pattern.compile("@bot\\.message_handler\\s*\\(\\s*commands\\s*=\\s*\\[([^\\]]+)\\]\\s*\\)[\\s\\S]*?bot\\.(?:reply_to|send_message)\\s*\\([^,]+,\\s*f?['\"]([^'\"]+)['\"]");
        java.util.regex.Matcher tm = tp.matcher(code);
        while (tm.find()) {
            String cmds = tm.group(1);
            String reply = unescapePyText(tm.group(2));
            java.util.regex.Matcher cm = java.util.regex.Pattern.compile("['\"]([^'\"]+)['\"]").matcher(cmds);
            while (cm.find()) {
                map.put(cm.group(1).trim().toLowerCase(), reply);
            }
        }
        java.util.regex.Pattern as = java.util.regex.Pattern.compile("@dp\\.message\\s*\\(\\s*CommandStart\\s*\\(\\s*\\)\\s*\\)[\\s\\S]*?message\\.(?:answer|reply)\\s*\\(\\s*f?['\"]([^'\"]+)['\"]");
        java.util.regex.Matcher asm = as.matcher(code);
        if (asm.find()) {
            map.put("start", unescapePyText(asm.group(1)));
        }
        java.util.regex.Pattern ac = java.util.regex.Pattern.compile("@dp\\.message\\s*\\(\\s*Command\\s*\\(\\s*['\"]([^'\"]+)['\"]\\s*\\)\\s*\\)[\\s\\S]*?message\\.(?:answer|reply)\\s*\\(\\s*f?['\"]([^'\"]+)['\"]");
        java.util.regex.Matcher acm = ac.matcher(code);
        while (acm.find()) {
            map.put(acm.group(1).trim().toLowerCase(), unescapePyText(acm.group(2)));
        }
        java.util.regex.Pattern af = java.util.regex.Pattern.compile("@dp\\.message\\s*\\(\\s*F\\.text\\s*\\)[\\s\\S]*?message\\.(?:answer|reply)\\s*\\(\\s*f?['\"]([^'\"]+)['\"]");
        java.util.regex.Matcher afm = af.matcher(code);
        if (afm.find()) {
            map.put("__echo__", unescapePyText(afm.group(1)));
        }
        if (map.isEmpty()) {
            java.util.regex.Matcher rm = java.util.regex.Pattern.compile("(?:bot\\.(?:reply_to|send_message)\\s*\\([^,]+,|message\\.(?:answer|reply)\\s*\\()\\s*f?['\"]([^'\"]+)['\"]").matcher(code);
            if (rm.find()) {
                String txt = unescapePyText(rm.group(1));
                map.put("start", txt);
                map.put("help", txt);
            }
        }
        return map;
    }

    String formatBotReply(String tpl, String text, String firstName) {
        return tpl.replace("{message.text}", text)
            .replace("{message.from_user.first_name}", firstName)
            .replace("{first_name}", firstName);
    }

    void sendTgMessage(String token, long chatId, long replyTo, String text) throws Exception {
        String apiUrl = "https://api.telegram.org/bot" + token + "/sendMessage";
        JSONObject payload = new JSONObject();
        payload.put("chat_id", chatId);
        payload.put("text", text);
        if (replyTo > 0) payload.put("reply_to_message_id", replyTo);
        byte[] data = payload.toString().getBytes("UTF-8");
        botTxBytes += data.length;
        HttpURLConnection conn = (HttpURLConnection) new URL(apiUrl).openConnection();
        conn.setRequestMethod("POST");
        conn.setDoOutput(true);
        conn.setConnectTimeout(15000);
        conn.setReadTimeout(20000);
        conn.setRequestProperty("Content-Type", "application/json; charset=UTF-8");
        OutputStream os = conn.getOutputStream();
        os.write(data);
        os.flush();
        os.close();
        InputStream is = conn.getResponseCode() < 400 ? conn.getInputStream() : conn.getErrorStream();
        if (is != null) {
            byte[] buf = new byte[4096];
            int rn;
            while ((rn = is.read(buf)) > 0) { botRxBytes += rn; }
            is.close();
        }
        conn.disconnect();
        showBotNotification(botTitle, botNetText());
    }

    /** Long-poll запрос, который можно оборвать снаружи (tgConn) при остановке бота. */
    String pollText(String urlStr) throws IOException {
        HttpURLConnection conn = openHttpConn(urlStr);
        tgConn = conn;
        try {
            InputStream in = conn.getInputStream();
            ByteArrayOutputStream baos = new ByteArrayOutputStream();
            byte[] buf = new byte[16384];
            int n;
            while ((n = in.read(buf)) > 0) baos.write(buf, 0, n);
            in.close();
            return new String(baos.toByteArray(), "UTF-8");
        } finally {
            tgConn = null;
            conn.disconnect();
        }
    }

    static void abortTgPoll() {
        final HttpURLConnection c = tgConn;
        if (c == null) return;
        // закрытие сокета — не на главном потоке (StrictMode)
        new Thread(new Runnable() { public void run() { try { c.disconnect(); } catch (Throwable ignored) { } } }).start();
    }

    /** Завершает запуск `gen`, только если он ещё актуален (не заменён новым и не остановлен вручную). */
    void finishBot(int gen) {
        if (gen != botGen) return;
        botRunning = false;
        killPyProc();
        releaseBotWakeLock();
        clearBotNotification();
        BotService.end(this);
        send('Y', "RUN:0");
    }

    void failStart(int gen, String msg) {
        send('Y', "ERR:" + msg);
        finishBot(gen);
    }

    void runTelegramBot(final String dir, final String entry, final int myGen) {
        botRxBytes = 0;
        botTxBytes = 0;
        botTitle = "ARTEX Bot";
        acquireBotWakeLock();
        BotService.begin(this, botTitle, "Подключение...");
        new Thread(new Runnable() {
            public void run() {
                try {
                    File botFile = new File(dir, entry);
                    if (!botFile.exists()) {
                        send('Y', "ERR:Не найден " + entry);
                        return;
                    }
                    String code = readFileUtf8(botFile);
                    String token = extractBotToken(code);
                    if (token.isEmpty() || "PUT_YOUR_TOKEN_HERE".equals(token)) {
                        send('Y', "ERR:Укажите TOKEN в " + entry);
                        return;
                    }
                    HashMap<String, String> cmds = parseBotCommands(code);
                    String meRaw = readHttpText("https://api.telegram.org/bot" + token + "/getMe");
                    botRxBytes += meRaw.getBytes("UTF-8").length;
                    JSONObject meObj = new JSONObject(meRaw);
                    if (!meObj.optBoolean("ok", false)) {
                        send('Y', "ERR:Неверный TOKEN");
                        return;
                    }
                    String botName = meObj.getJSONObject("result").optString("username", "bot");
                    botTitle = "ARTEX: @" + botName;
                    showBotNotification(botTitle, botNetText());
                    botLog("Подключено: @" + botName + " (команд: " + cmds.size() + ")");
                    long offset = 0;
                    while (botRunning && myGen == botGen) {
                        try {
                            String url = "https://api.telegram.org/bot" + token + "/getUpdates?timeout=15&offset=" + offset;
                            String raw = pollText(url);
                            if (!botRunning || myGen != botGen) break;
                            botRxBytes += raw.getBytes("UTF-8").length;
                            showBotNotification(botTitle, botNetText());
                            JSONObject root = new JSONObject(raw);
                            JSONArray arr = root.optJSONArray("result");
                            if (arr != null) {
                                for (int i = 0; i < arr.length(); i++) {
                                    JSONObject upd = arr.getJSONObject(i);
                                    offset = Math.max(offset, upd.optLong("update_id", 0) + 1);
                                    JSONObject msg = upd.optJSONObject("message");
                                    if (msg == null) continue;
                                    long chatId = msg.getJSONObject("chat").getLong("id");
                                    long msgId = msg.optLong("message_id", 0);
                                    String text = msg.optString("text", "").trim();
                                    if (text.isEmpty()) continue;
                                    JSONObject from = msg.optJSONObject("from");
                                    String firstName = from != null ? from.optString("first_name", "") : "";
                                    botLog("<< " + text);
                                    String rawReply = null;
                                    if (text.startsWith("/")) {
                                        String key = text.substring(1).split("[\\s@]")[0].toLowerCase();
                                        rawReply = cmds.get(key);
                                    }
                                    if (rawReply == null) {
                                        rawReply = cmds.get("__echo__");
                                    }
                                    if (rawReply != null) {
                                        String reply = formatBotReply(rawReply, text, firstName);
                                        sendTgMessage(token, chatId, msgId, reply);
                                        botLog(">> " + reply);
                                    }
                                }
                            }
                        } catch (Exception loopErr) {
                            if (!botRunning || myGen != botGen) break;
                            botLog("Сеть: " + (loopErr.getMessage() != null ? loopErr.getMessage() : loopErr.toString()));
                            try { Thread.sleep(2000); } catch (InterruptedException ignored) { }
                        }
                    }
                } catch (Exception e) {
                    if (myGen == botGen) send('Y', "ERR:" + (e.getMessage() != null ? e.getMessage() : e.toString()));
                } finally {
                    // «Бот остановлен» шлёт только актуальный запуск: старый поток не должен гасить новый
                    finishBot(myGen);
                }
            }
        }).start();
    }

    static void botLog(String line) {
        line = line.replace('\r', ' ').replace('\n', ' ');
        synchronized (botLogBuf) {
            botLogBuf.add(line);
            while (botLogBuf.size() > 80) botLogBuf.remove(0);
        }
        if (uiVisible) send('Y', "BOT:" + line);
    }

    static void killPyProc() {
        java.lang.Process p = pyProc;
        pyProc = null;
        if (p != null) {
            try { p.destroy(); } catch (Throwable ignored) { }
            try { if (Build.VERSION.SDK_INT >= 26) p.destroyForcibly(); } catch (Throwable ignored) { }
        }
    }

    static void stopBotFromService() {
        botRunning = false;
        botGen++;
        killPyProc();
        abortTgPoll();
        try {
            if (botWakeLock != null && botWakeLock.isHeld()) botWakeLock.release();
        } catch (Throwable ignored) { }
        send('Y', "RUN:0");
    }

    void stopBotNow() {
        botRunning = false;
        botGen++;
        killPyProc();
        abortTgPoll();
        releaseBotWakeLock();
        clearBotNotification();
        BotService.end(this);
    }

    @Override protected void onResume() {
        super.onResume();
        uiVisible = true;
        syncBotToUi();
    }

    /** Экран мог быть закрыт/пересоздан, пока бот жил в сервисе: заново сообщаем интерфейсу, жив ли бот, и отдаём весь журнал. */
    void syncBotToUi() {
        if (!started) return;
        if (botRunning) {
            java.util.ArrayList<String> copy;
            synchronized (botLogBuf) { copy = new java.util.ArrayList<String>(botLogBuf); }
            StringBuilder sb = new StringBuilder("LOGS:");
            for (int i = 0; i < copy.size(); i++) {
                if (i > 0) sb.append('\n');
                sb.append(copy.get(i));
            }
            send('Y', sb.toString());
        } else {
            send('Y', "RUN:0");
        }
    }

    @Override protected void onPause() {
        uiVisible = false;
        super.onPause();
    }

    void askBatteryOnce() {
        try {
            if (Build.VERSION.SDK_INT < 23) return;
            android.content.SharedPreferences sp = getSharedPreferences("artex", MODE_PRIVATE);
            PowerManager pm = (PowerManager) getSystemService(POWER_SERVICE);
            if (pm == null || sp.getBoolean("bat_asked", false) || pm.isIgnoringBatteryOptimizations(getPackageName())) return;
            sp.edit().putBoolean("bat_asked", true).apply();
            Intent i = new Intent(android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS);
            i.setData(android.net.Uri.parse("package:" + getPackageName()));
            startActivity(i);
        } catch (Throwable ignored) { }
    }

    java.io.File findPyIn(File dir, int depth) {
        if (dir == null || !dir.isDirectory() || depth > 3) return null;
        File bin = new File(dir, "bin");
        String[] names = {"python3", "python", "python3.14", "python3.13", "python3.12", "python3.11", "python3.10", "python3.9"};
        for (int i = 0; i < names.length; i++) {
            File f = new File(bin, names[i]);
            if (f.isFile()) {
                f.setExecutable(true, false);
                return f;
            }
        }
        File[] kids = dir.listFiles();
        if (kids != null) {
            for (int i = 0; i < kids.length; i++) {
                File k = kids[i];
                String n = k.getName();
                if (k.isDirectory() && !n.equals("lib") && !n.equals("bin") && !n.equals("py_libs")) {
                    File r = findPyIn(k, depth + 1);
                    if (r != null) return r;
                }
            }
        }
        return null;
    }

    File findPython() {
        return findPyIn(new File(getFilesDir(), "python"), 0);
    }

    ProcessBuilder pyBuilder(File py, String dir, String... args) {
        File home = py.getParentFile().getParentFile();
        String libs = new File(dir, "py_libs").getAbsolutePath();
        java.util.ArrayList<String> cmd = new java.util.ArrayList<String>();
        cmd.add(py.getAbsolutePath());
        for (int i = 0; i < args.length; i++) cmd.add(args[i]);
        ProcessBuilder pb = new ProcessBuilder(cmd);
        pb.directory(new File(dir));
        pb.redirectErrorStream(true);
        java.util.Map<String, String> env = pb.environment();
        env.put("PYTHONHOME", home.getAbsolutePath());
        env.put("PYTHONPATH", dir + ":" + libs);
        String oldLd = env.get("LD_LIBRARY_PATH");
        String ld = new File(home, "lib").getAbsolutePath();
        env.put("LD_LIBRARY_PATH", oldLd == null || oldLd.isEmpty() ? ld : ld + ":" + oldLd);
        env.put("SSL_CERT_DIR", "/system/etc/security/cacerts"); // системные сертификаты Android для ssl/urllib
        env.put("PYTHONUNBUFFERED", "1");
        env.put("PYTHONIOENCODING", "utf-8");
        env.put("HOME", dir);
        env.put("TMPDIR", getCacheDir().getAbsolutePath());
        loadDotEnv(new File(dir, ".env"), env);
        return pb;
    }

    /** Файл .env рядом со скриптом: строки KEY=VALUE (можно с export и кавычками) попадают в окружение Python. */
    void loadDotEnv(File f, java.util.Map<String, String> env) {
        if (!f.isFile()) return;
        try {
            String[] lines = readFileUtf8(f).split("\\r?\\n");
            for (int i = 0; i < lines.length; i++) {
                String t = lines[i].trim();
                if (t.isEmpty() || t.startsWith("#")) continue;
                if (t.startsWith("export ")) t = t.substring(7).trim();
                int eq = t.indexOf('=');
                if (eq <= 0) continue;
                String k = t.substring(0, eq).trim();
                String v = t.substring(eq + 1).trim();
                if (v.length() >= 2 && (v.charAt(0) == '"' || v.charAt(0) == '\'') && v.charAt(v.length() - 1) == v.charAt(0)) {
                    v = v.substring(1, v.length() - 1);
                }
                if (k.matches("[A-Za-z_][A-Za-z0-9_]*")) env.put(k, v);
            }
        } catch (Throwable ignored) { }
    }

    boolean pythonWorks(File py) {
        return pythonCheck(py) == null;
    }

    /** null — Python запускается; иначе короткое описание, почему нет. */
    String pythonCheck(File py) {
        try {
            java.lang.Process p = pyBuilder(py, getFilesDir().getAbsolutePath(), "-c", "import sys;print(sys.version)").start();
            long end = System.currentTimeMillis() + 15000;
            while (System.currentTimeMillis() < end) {
                try {
                    int rc = p.exitValue();
                    if (rc == 0) return null;
                    byte[] b = new byte[400];
                    int n = p.getInputStream().read(b);
                    return "код " + rc + (n > 0 ? ": " + new String(b, 0, n, "UTF-8").trim() : "");
                } catch (IllegalThreadStateException notYet) {
                    try { Thread.sleep(50); } catch (InterruptedException ignored) { }
                }
            }
            p.destroy();
            return "не ответил за 15 секунд";
        } catch (Throwable e) {
            return e.getMessage() != null ? e.getMessage() : e.toString();
        }
    }

    void runPython(File py, String dir, String entry, boolean restart, final int myGen) {
        botRxBytes = 0;
        botTxBytes = 0;
        botTitle = "ARTEX: " + entry;
        acquireBotWakeLock();
        BotService.begin(this, botTitle, "Запуск...");
        botLog("Python: " + py.getAbsolutePath());
        long delay = 2000;
        try {
            while (botRunning && myGen == botGen) {
                long t0 = System.currentTimeMillis();
                int code = -1;
                try {
                    java.lang.Process p = pyBuilder(py, dir, "-u", entry).start();
                    if (!botRunning || myGen != botGen) { p.destroy(); break; }
                    pyProc = p;
                    showBotNotification(botTitle, "Работает в фоне");
                    BufferedReader r = new BufferedReader(new InputStreamReader(p.getInputStream(), "UTF-8"));
                    String line;
                    while ((line = r.readLine()) != null) botLog(line);
                    code = p.waitFor();
                } catch (Exception e) {
                    botLog("Ошибка запуска: " + (e.getMessage() != null ? e.getMessage() : e.toString()));
                }
                if (!botRunning || myGen != botGen) break;
                botLog("Процесс завершён, код " + code);
                if (!restart || code == 0) break;
                if (System.currentTimeMillis() - t0 > 60000) delay = 2000;
                botLog("Перезапуск через " + (delay / 1000) + " с");
                try { Thread.sleep(delay); } catch (InterruptedException ignored) { }
                delay = Math.min(delay * 2, 30000);
            }
        } finally {
            finishBot(myGen);
        }
    }

    void startPythonEntry(final String dir, final String entry, final boolean asBot) {
        // Состояние «бот работает» ставим сразу и синхронно: так интерфейс и Java не расходятся,
        // а любые поздние сообщения прошлого запуска (другой gen) уже ничего не сломают.
        final int gen = ++botGen;
        botRunning = true;
        killPyProc();
        abortTgPoll();
        synchronized (botLogBuf) { botLogBuf.clear(); }
        runOnUiThread(new Runnable() { public void run() { askBatteryOnce(); } });
        new Thread(new Runnable() {
            public void run() {
                try {
                    File script = new File(dir, entry);
                    if (!script.isFile()) {
                        failStart(gen, "Не найден " + entry);
                        return;
                    }
                    // библиотеки/Python ещё ставятся — ждём, иначе бот упадёт на import
                    boolean waited = false;
                    while (pyJobs.get() > 0 && gen == botGen) {
                        if (!waited) { waited = true; botLog("Жду установку библиотек..."); }
                        try { Thread.sleep(300); } catch (InterruptedException ignored) { }
                    }
                    if (gen != botGen) return;
                    File py = ensurePython(true);
                    if (gen != botGen) return;
                    if (py != null) {
                        runPython(py, dir, entry, asBot, gen);
                        return;
                    }
                    String why = pyError;
                    // Упрощённый режим — только для Telegram-ботов. Обычный .py (например, выгрузка на GitHub)
                    // нельзя выполнить без Python, и подставлять ему чужой токен нельзя.
                    boolean tgToken = extractBotToken(readFileUtf8(script)).matches("\\d{6,}:[A-Za-z0-9_-]{30,}");
                    if (asBot || tgToken) {
                        botLog(why);
                        botLog("Работаю в упрощённом режиме (только команды с ответами)");
                        runTelegramBot(dir, entry, gen);
                        return;
                    }
                    failStart(gen, why);
                } catch (Throwable e) {
                    failStart(gen, e.getMessage() != null ? e.getMessage() : e.toString());
                }
            }
        }).start();
    }

    void handlePython(final String action, final String arg, final String dir) {
        if ("bot_start".equals(action)) {
            startPythonEntry(dir, "bot.py", true);
            return;
        }
        if ("run".equals(action)) {
            File sf = new File(arg);
            startPythonEntry(sf.getParent() != null ? sf.getParent() : dir, sf.getName(), false);
            return;
        }
        if ("bot_stop".equals(action)) {
            stopBotNow();
            return;
        }
        final boolean install = "libs".equals(action) || "runtime".equals(action);
        if (install) pyJobs.incrementAndGet(); // синхронно, до запроса «run», который придёт следующим кадром
        new Thread(new Runnable() {
            public void run() {
                try {
                    final File pyDir = new File(getFilesDir(), "python");
                    final File stamp = new File(pyDir, "INSTALLED");
                    if ("status".equals(action)) {
                        if (stamp.exists()) {
                            send('Y', "STATUS:Python: установлен");
                        } else {
                            send('Y', "STATUS:Python: упрощённый режим (нет сборки под Android)");
                        }
                        return;
                    }
                    if ("runtime".equals(action)) {
                        File py = ensurePython(false);
                        if (py != null) send('Y', "OK:Python готов");
                        else send('Y', "ERR:" + pyError);
                        return;
                    }
                    if ("libs".equals(action)) {
                        File libsDir = new File(dir != null && !dir.isEmpty() ? new File(dir) : pyDir, "py_libs");
                        libsDir.mkdirs();
                        String[] parts = arg.split("[,;\\s]+");
                        int okCount = 0;
                        for (int i = 0; i < parts.length; i++) {
                            String pkg = parts[i].trim();
                            if (pkg.isEmpty()) continue;
                            okCount += installPyLib(pkg, libsDir);
                        }
                        if (okCount > 0) {
                            FileOutputStream sf = new FileOutputStream(new File(libsDir, ".installed"));
                            sf.write(arg.trim().getBytes("UTF-8"));
                            sf.close();
                        }
                        send('Y', "OK:Установлено библиотек: " + okCount);
                        return;
                    }
                    send('Y', "ERR:Неизвестная команда Python");
                } catch (Exception e) {
                    String msg = e.getMessage() != null ? e.getMessage() : e.toString();
                    send('Y', "ERR:" + msg);
                } finally {
                    if (install) pyJobs.decrementAndGet();
                }
            }
        }).start();
    }

    @Override protected void onDestroy() {
        handleMusic("stop", "0", "");
        if (soundPool != null) { soundPool.release(); soundPool = null; }
        super.onDestroy();
    }

    @Override public void onBackPressed() {
        if (started && (state() & 4) != 0) send('B', "");
        else super.onBackPressed();
    }

    // Рисуем в уменьшенном буфере (длинная сторона не больше 1600 px) и растягиваем на экран: заметно быстрее на больших экранах.
    // ---------- ввод прямо в поле инспектора: системная клавиатура ----------
    EditText inlineField;
    View inlineScreen;

    void closeInline() {
        if (inlineField == null) return;
        ((android.view.inputmethod.InputMethodManager) getSystemService(INPUT_METHOD_SERVICE))
            .hideSoftInputFromWindow(inlineField.getWindowToken(), 0);
        ((ViewGroup) inlineField.getParent()).removeView(inlineField);
        inlineField = null;
        if (inlineScreen != null) inlineScreen.setTranslationY(0);
        getWindow().getDecorView().setSystemUiVisibility(0x1706);
    }

    /** mode: "num" | "text" | "close"; bottom — низ поля в долях высоты экрана. */
    void inline(String mode, String bottom, String old) {
        closeInline();
        if (mode.equals("close")) return;
        final EditText field = new EditText(this) {
            @Override public boolean onKeyPreIme(int code, KeyEvent e) {
                if (code != KeyEvent.KEYCODE_BACK) return super.onKeyPreIme(code, e);
                if (e.getAction() == KeyEvent.ACTION_UP) { send('D', ""); closeInline(); }
                return true;
            }
        };
        field.setSingleLine(true);
        field.setAlpha(0f);
        // для чисел — цифровая клавиатура (есть знаки для /2, *3, +10)
        field.setInputType(mode.equals("num") ? InputType.TYPE_CLASS_PHONE : InputType.TYPE_CLASS_TEXT);
        field.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_DONE
            | android.view.inputmethod.EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        field.setText(old);
        field.selectAll();
        field.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence s, int a, int b, int c) { }
            public void onTextChanged(CharSequence s, int a, int b, int c) { send('L', s.toString()); }
            public void afterTextChanged(Editable s) { }
        });
        field.setOnEditorActionListener(new TextView.OnEditorActionListener() {
            public boolean onEditorAction(TextView v, int action, KeyEvent e) {
                send('D', "");
                closeInline();
                return true;
            }
        });
        inlineField = field;
        addContentView(field, new ViewGroup.LayoutParams(1, 1));
        // поднимаем кадр, чтобы поле оказалось выше клавиатуры
        ViewGroup content = (ViewGroup) findViewById(android.R.id.content);
        inlineScreen = content.getChildAt(0);
        // поднимаем ровно настолько, чтобы поле было над клавиатурой
        boolean land = inlineScreen.getWidth() > inlineScreen.getHeight();
        float over = Float.parseFloat(bottom) - (land ? 0.40f : 0.56f);
        inlineScreen.setTranslationY(-Math.max(0f, over) * inlineScreen.getHeight());
        field.requestFocus();
        field.post(new Runnable() {
            public void run() {
                ((android.view.inputmethod.InputMethodManager) getSystemService(INPUT_METHOD_SERVICE))
                    .showSoftInput(field, 0);
            }
        });
    }

    /** Частота кадров проекта: 0 как у устройства, 1..4 = 30/60/90/120, 5 максимум экрана.
     *  Просим у системы подходящий режим дисплея; потолок кадров (30/60/90/120) держит сама игра. */
    void applyFps(int mode) {
        try {
            WindowManager.LayoutParams lp = getWindow().getAttributes();
            float want = mode >= 1 && mode <= 4 ? new float[]{30f, 60f, 90f, 120f}[mode - 1] : 0f;
            int modeId = 0;
            float rate = 0f;
            if (android.os.Build.VERSION.SDK_INT >= 23 && mode != 0) {
                Display d = getWindowManager().getDefaultDisplay();
                Display.Mode cur = d.getMode();
                Display.Mode best = null;
                for (Display.Mode m : d.getSupportedModes()) {
                    if (m.getPhysicalWidth() != cur.getPhysicalWidth() || m.getPhysicalHeight() != cur.getPhysicalHeight()) continue;
                    float r = m.getRefreshRate();
                    if (mode == 5) {
                        if (best == null || r > best.getRefreshRate()) best = m;
                    } else {
                        // самый экономный режим, кратный нужной частоте (30 → 60, 90 → 90, 120 → 120)
                        float q = r / want;
                        boolean ok = r >= want - 0.5f && Math.abs(q - Math.round(q)) < 0.03f;
                        if (ok && (best == null || r < best.getRefreshRate())) best = m;
                    }
                }
                if (best == null && mode != 5) {
                    // нет подходящего кратного режима — берём ближайший не ниже, иначе самый высокий
                    for (Display.Mode m : d.getSupportedModes()) {
                        if (m.getPhysicalWidth() != cur.getPhysicalWidth() || m.getPhysicalHeight() != cur.getPhysicalHeight()) continue;
                        float r = m.getRefreshRate();
                        if (best == null || (r >= want && (best.getRefreshRate() < want || r < best.getRefreshRate())) || (best.getRefreshRate() < want && r > best.getRefreshRate())) best = m;
                    }
                }
                if (best != null) { modeId = best.getModeId(); rate = best.getRefreshRate(); }
            } else if (mode == 5) {
                rate = 120f;
            } else {
                rate = want;
            }
            lp.preferredRefreshRate = rate;
            if (android.os.Build.VERSION.SDK_INT >= 23) lp.preferredDisplayModeId = modeId;
            getWindow().setAttributes(lp);
        } catch (Throwable t) {
            // старые системы / нестандартные экраны: остаёмся на частоте по умолчанию
        }
    }

    class Screen extends View {
        Bitmap bmp; ByteBuffer buf; int orient = -1; int fpsMode = -1;
        int bw = 1, bh = 1;
        final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG);
        Screen(Context c) { super(c); }

        @Override protected void onSizeChanged(int w, int h, int ow, int oh) {
            float k = Math.min(1f, 1600f / Math.max(w, h));
            bw = Math.max(1, Math.round(w * k));
            bh = Math.max(1, Math.round(h * k));
            bmp = Bitmap.createBitmap(bw, bh, Bitmap.Config.ARGB_8888);
            buf = ByteBuffer.allocateDirect(bw * bh * 4);
            size(bw, bh);
        }

        @Override protected void onDraw(Canvas c) {
            buf.rewind();
            if (copy(buf)) bmp.copyPixelsFromBuffer(buf);
            c.scale(getWidth() / (float) bw, getHeight() / (float) bh);
            c.drawBitmap(bmp, 0, 0, paint);
            int o = state() & 3;
            if (o != orient) {
                orient = o;
                // 0 = портрет, 1 = альбом, 2 = авто
                ((Activity) getContext()).setRequestedOrientation(o == 0 ? android.content.pm.ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
                    : o == 1 ? android.content.pm.ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE
                    : android.content.pm.ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
            }
            int fm = state() >> 3;
            if (fm != fpsMode) {
                fpsMode = fm;
                applyFps(fm);
            }
            byte[] r = request();
            if (r != null) {
                try {
                    // вид \u001f заголовок \u001f доп \u001f значение
                    String[] f = new String(r, "UTF-8").split("\u001f", 4);
                    char kind = f[0].charAt(0);
                    if (kind == 'P' && f[1].equals(":pyfile")) browsePy(new File(f[3]));
                    else if (kind == 'P') { current = new File(f[3]); if (f[1].equals(":font")) browseFont(current.getParentFile()); else if (f[1].startsWith(":sound:")) { currentSoundsDir = f[1].substring(7); browseSound(current.getParentFile()); } else { currentImagesDir = f[1].isEmpty() ? "images" : f[1]; browse(current.getParentFile()); } }
                    else if (kind == 'A') playSoundFile(f[3]);
                    else if (kind == 'M') handleMusic(f[1], f[2], f[3]);
                    else if (kind == 'K') { String[] m = f[2].split("\\|", 3); ApkBuilder.build((Activity) getContext(), f[3], f[1], m.length > 0 ? m[0] : "", m.length > 1 ? m[1] : "", m.length > 2 ? m[2] : ""); }
                    else if (kind == 'S') editCode(f[1], f[2], f[3]);
                    else if (kind == 'N') inline(f[1], f[2], f[3]);
                    else if (kind == 'H') handleHttp(f[1], f[2], f[3]);
                    else if (kind == 'U') openUrl(f[3]);
                    else if (kind == 'Y') handlePython(f[1], f[2], f[3]);
                    else editText(f[1], f[3], f[2].equals("live"));
                } catch (Exception e) { toast("Ошибка: " + e.getMessage()); }
            }
            postInvalidateOnAnimation();
        }

        @Override public boolean onTouchEvent(MotionEvent e) {
            int a = e.getActionMasked();
            float sx = bw / (float) Math.max(1, getWidth());
            float sy = bh / (float) Math.max(1, getHeight());
            if (a == MotionEvent.ACTION_DOWN || a == MotionEvent.ACTION_POINTER_DOWN) {
                int i = e.getActionIndex();
                touchId(e.getPointerId(i), 0, e.getX(i) * sx, e.getY(i) * sy);
            } else if (a == MotionEvent.ACTION_MOVE) {
                for (int i = 0; i < e.getPointerCount(); i++) {
                    touchId(e.getPointerId(i), 2, e.getX(i) * sx, e.getY(i) * sy);
                }
            } else if (a == MotionEvent.ACTION_UP || a == MotionEvent.ACTION_POINTER_UP) {
                int i = e.getActionIndex();
                touchId(e.getPointerId(i), 1, e.getX(i) * sx, e.getY(i) * sy);
            } else if (a == MotionEvent.ACTION_CANCEL) {
                for (int i = 0; i < e.getPointerCount(); i++) {
                    touchId(e.getPointerId(i), 1, e.getX(i) * sx, e.getY(i) * sy);
                }
            }
            return true;
        }
    }
}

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

public class MainActivity extends Activity {
    // Реализация — в Rust (libpocketnodes.so, platform/android.rs)
    static native void start(String files, String project);
    static native void size(int w, int h);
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
        try { result(kind, s.getBytes("UTF-8")); } catch (UnsupportedEncodingException e) { }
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
                    if (kind == 'P') { current = new File(f[3]); if (f[1].equals(":font")) browseFont(current.getParentFile()); else if (f[1].startsWith(":sound:")) { currentSoundsDir = f[1].substring(7); browseSound(current.getParentFile()); } else { currentImagesDir = f[1].isEmpty() ? "images" : f[1]; browse(current.getParentFile()); } }
                    else if (kind == 'A') playSoundFile(f[3]);
                    else if (kind == 'M') handleMusic(f[1], f[2], f[3]);
                    else if (kind == 'K') { String[] m = f[2].split("\\|", 3); ApkBuilder.build((Activity) getContext(), f[3], f[1], m.length > 0 ? m[0] : "", m.length > 1 ? m[1] : "", m.length > 2 ? m[2] : ""); }
                    else if (kind == 'S') editCode(f[1], f[2], f[3]);
                    else if (kind == 'N') inline(f[1], f[2], f[3]);
                    else if (kind == 'H') handleHttp(f[1], f[2], f[3]);
                    else if (kind == 'U') openUrl(f[3]);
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

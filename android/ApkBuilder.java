package com.pocketnodes;

import android.app.*;
import android.content.*;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.os.*;
import android.util.Base64;
import java.io.*;
import java.math.BigInteger;
import java.security.*;
import java.security.spec.*;
import java.security.cert.*;
import java.util.*;
import java.util.zip.*;

public class ApkBuilder {

    public static void build(final Activity act, final String projDir, final String rawName) {
        build(act, projDir, rawName, "", "");
    }

    public static void build(final Activity act, final String projDir, final String rawName, final String rawPkg, final String rawVer) {
        build(act, projDir, rawName, rawPkg, rawVer, "");
    }

    public static void build(final Activity act, final String projDir, final String rawName, final String rawPkg, final String rawVer, final String rawIcon) {
        final String cleanName = sanitizeName(rawName);
        final String appLabel = (rawName == null || rawName.trim().isEmpty()) ? cleanName : rawName.trim();
        final String cleanPkg = sanitizePkg(rawPkg, cleanName);
        final String cleanVer = (rawVer == null || rawVer.trim().isEmpty()) ? "1.0" : rawVer.trim();
        final AlertDialog prog = new AlertDialog.Builder(act, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle("Сборка APK")
            .setMessage("Упаковка «" + appLabel + "»\nПакет: " + cleanPkg)
            .setCancelable(false)
            .create();
        prog.show();

        new Thread(new Runnable() {
            public void run() {
                try {
                    final File outFile = buildInternal(act, new File(projDir), cleanName, appLabel, cleanPkg, cleanVer, rawIcon);
                    act.runOnUiThread(new Runnable() {
                        public void run() {
                            try { prog.dismiss(); } catch (Exception ignored) { }
                            showDone(act, outFile, appLabel, cleanPkg);
                        }
                    });
                } catch (final Throwable e) {
                    act.runOnUiThread(new Runnable() {
                        public void run() {
                            try { prog.dismiss(); } catch (Exception ignored) { }
                            new AlertDialog.Builder(act, android.R.style.Theme_DeviceDefault_Dialog_Alert)
                                .setTitle("Ошибка сборки APK")
                                .setMessage(String.valueOf(e.getMessage()))
                                .setPositiveButton("OK", null)
                                .show();
                        }
                    });
                }
            }
        }).start();
    }

    static void showDone(final Activity act, final File outFile, String appLabel, String pkg) {
        new AlertDialog.Builder(act, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle("APK собран!")
            .setMessage("Имя: " + appLabel + "\nПакет: " + pkg + "\nФайл: " + outFile.getAbsolutePath())
            .setPositiveButton("Установить", new DialogInterface.OnClickListener() {
                public void onClick(DialogInterface d, int w) {
                    try {
                        StrictMode.setVmPolicy(new StrictMode.VmPolicy.Builder().build());
                        Intent it = new Intent(Intent.ACTION_VIEW);
                        it.setDataAndType(Uri.fromFile(outFile), "application/vnd.android.package-archive");
                        it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                        act.startActivity(it);
                    } catch (Exception ex) {
                        android.widget.Toast.makeText(act, "Откройте файл вручную в Загрузках", android.widget.Toast.LENGTH_LONG).show();
                    }
                }
            })
            .setNegativeButton("Закрыть", null)
            .show();
    }

    static String sanitizeName(String s) {
        if (s == null) return "Game";
        String t = s.trim().replaceAll("[\\\\/:*?\"<>|]", "_");
        return t.isEmpty() ? "Game" : t;
    }

    static String sanitizePkg(String rawPkg, String appName) {
        if (rawPkg != null) {
            String p = rawPkg.trim().toLowerCase(Locale.US);
            if (!p.equals("com.artemforand.artex") && p.matches("[a-z][a-z0-9_]*(\\.[a-z][a-z0-9_]*)+")) {
                return p;
            }
        }
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < appName.length(); i++) {
            char c = Character.toLowerCase(appName.charAt(i));
            if ((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '_') sb.append(c);
            else if (c == ' ' || c == '-') { if (sb.length() > 0 && sb.charAt(sb.length() - 1) != '_') sb.append('_'); }
        }
        String slug = sb.toString().replaceAll("^_+|_+$", "");
        if (slug.isEmpty() || !Character.isLetter(slug.charAt(0))) {
            slug = "game_" + Integer.toHexString(Math.abs(appName.hashCode()));
        }
        return "com.artex." + slug;
    }

    static File resolveOutput(File projDir, String name) {
        File dl = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS);
        if (dl != null && (dl.exists() || dl.mkdirs()) && dl.canWrite()) {
            return new File(dl, name + ".apk");
        }
        File parent = projDir.getParentFile();
        if (parent != null && parent.canWrite()) {
            return new File(parent, name + ".apk");
        }
        return new File(projDir, name + ".apk");
    }

    static Bitmap loadCustomIcon(File projDir, String rawIcon) {
        if (rawIcon == null) return null;
        String rel = rawIcon.trim().replace('\\', '/');
        while (rel.startsWith("/")) rel = rel.substring(1);
        if (rel.startsWith("res/")) rel = rel.substring(4);
        if (rel.isEmpty()) return null;
        File f = new File(projDir, rel);
        if (!f.isFile()) return null;
        return BitmapFactory.decodeFile(f.getAbsolutePath());
    }

    static int launcherIconSize(String entryName) {
        if (entryName.contains("mipmap-mdpi")) return 48;
        if (entryName.contains("mipmap-hdpi")) return 72;
        if (entryName.contains("mipmap-xhdpi")) return 96;
        if (entryName.contains("mipmap-xxhdpi")) return 144;
        return 192;
    }

    static boolean isLauncherIconEntry(String name) {
        return (name.startsWith("res/mipmap") || name.startsWith("res/drawable")) && name.endsWith("/ic_launcher.png");
    }

    static byte[] encodeScaledPng(Bitmap src, int sz) throws IOException {
        Bitmap scaled = (src.getWidth() == sz && src.getHeight() == sz) ? src : Bitmap.createScaledBitmap(src, sz, sz, true);
        ByteArrayOutputStream baos = new ByteArrayOutputStream();
        scaled.compress(Bitmap.CompressFormat.PNG, 100, baos);
        if (scaled != src) scaled.recycle();
        return baos.toByteArray();
    }

    static File buildInternal(Activity act, File projDir, String fileName, String appLabel, String pkgName, String verName, String rawIcon) throws Exception {
        Bitmap customIcon = loadCustomIcon(projDir, rawIcon);
        String srcApkPath = act.getApplicationInfo().sourceDir;
        File outFile = resolveOutput(projDir, fileName);
        File tmpFile = new File(act.getCacheDir(), "build_tmp.apk");

        KeyPair kp = loadOrCreateSigningKeyPair(act, pkgName);
        byte[] certDer = loadSigningCertificate(act, pkgName);

        Map<String, String> manifestDigests = new LinkedHashMap<String, String>();
        ZipOutputStream zos = new ZipOutputStream(new BufferedOutputStream(new FileOutputStream(tmpFile)));
        ZipFile zf = new ZipFile(srcApkPath);
        try {
            Enumeration<? extends ZipEntry> entries = zf.entries();
            byte[] buf = new byte[16384];
            while (entries.hasMoreElements()) {
                ZipEntry in = entries.nextElement();
                String name = in.getName();
                if (in.isDirectory()) continue;
                if (name.startsWith("META-INF/") || name.startsWith("assets/project/") || name.equals("assets/project.pak")) continue;

                ByteArrayOutputStream baos = new ByteArrayOutputStream();
                InputStream is = zf.getInputStream(in);
                int n;
                while ((n = is.read(buf)) > 0) baos.write(buf, 0, n);
                is.close();
                byte[] data = baos.toByteArray();

                if (name.equals("AndroidManifest.xml")) {
                    data = patchManifestAxml(data, appLabel, pkgName, verName);
                } else if (customIcon != null && isLauncherIconEntry(name)) {
                    data = encodeScaledPng(customIcon, launcherIconSize(name));
                }
                boolean keepStored = name.equals("resources.arsc") || (name.endsWith(".so") && in.getMethod() == ZipEntry.STORED);
                writeEntry(zos, name, data, keepStored, manifestDigests);
            }

            List<File> projFiles = new ArrayList<File>();
            collectFiles(projDir, projFiles);
            String base = projDir.getAbsolutePath();
            ByteArrayOutputStream pakBuf = new ByteArrayOutputStream();
            ZipOutputStream pakZip = new ZipOutputStream(pakBuf);
            SecureRandom rng = new SecureRandom();
            for (File f : projFiles) {
                String rel = f.getAbsolutePath().substring(base.length() + 1).replace(File.separatorChar, '/');
                if (rel.endsWith(".apk") || rel.startsWith(".git/") || rel.startsWith("build/")) continue;
                byte[] data = readAll(f);
                String low = rel.toLowerCase(Locale.US);
                if (low.endsWith(".lua") || low.endsWith(".tsene")) {
                    data = encryptWithHeader("ARTX1", data, rng);
                }
                ZipEntry pe = new ZipEntry(rel);
                pakZip.putNextEntry(pe);
                pakZip.write(data);
                pakZip.closeEntry();
            }
            ZipEntry se = new ZipEntry(".standalone");
            pakZip.putNextEntry(se);
            pakZip.write("1\n".getBytes("UTF-8"));
            pakZip.closeEntry();
            pakZip.close();
            byte[] pakData = encryptWithHeader("ARTXPAK1", pakBuf.toByteArray(), rng);
            writeEntry(zos, "assets/project.pak", pakData, false, manifestDigests);

            byte[] manifestBytes = buildManifest(manifestDigests);
            byte[] sfBytes = buildSignatureFile(manifestBytes, manifestDigests);
            byte[] rsaBytes = buildPkcs7(sfBytes, kp.getPrivate(), certDer);

            writeRawEntry(zos, "META-INF/MANIFEST.MF", manifestBytes);
            writeRawEntry(zos, "META-INF/CERT.SF", sfBytes);
            writeRawEntry(zos, "META-INF/CERT.RSA", rsaBytes);
        } finally {
            if (customIcon != null) customIcon.recycle();
            zf.close();
            zos.close();
        }

        copyFile(tmpFile, outFile);
        tmpFile.delete();
        return outFile;
    }


    static File signingDirectory(Activity act) throws IOException {
        File dir = new File(act.getFilesDir(), "artex_signing");
        if (!dir.exists() && !dir.mkdirs()) {
            throw new IOException("Не удалось создать хранилище ключа подписи");
        }
        return dir;
    }

    static String signingId(String pkgName) throws Exception {
        MessageDigest md = MessageDigest.getInstance("SHA-256");
        byte[] hash = md.digest(pkgName.getBytes("UTF-8"));
        StringBuilder sb = new StringBuilder();
        for (byte b : hash) sb.append(String.format(Locale.US, "%02x", b & 0xFF));
        return sb.toString();
    }

    static KeyPair loadOrCreateSigningKeyPair(Activity act, String pkgName) throws Exception {
        File dir = signingDirectory(act);
        String id = signingId(pkgName);
        File keyFile = new File(dir, id + ".key");
        File certFile = new File(dir, id + ".cer");

        if (keyFile.isFile() && certFile.isFile()) {
            try {
                byte[] keyBytes = readAll(keyFile);
                byte[] certBytes = readAll(certFile);
                KeyFactory factory = KeyFactory.getInstance("RSA");
                PrivateKey privateKey = factory.generatePrivate(new PKCS8EncodedKeySpec(keyBytes));
                CertificateFactory cf = CertificateFactory.getInstance("X.509");
                X509Certificate cert = (X509Certificate) cf.generateCertificate(new ByteArrayInputStream(certBytes));
                return new KeyPair(cert.getPublicKey(), privateKey);
            } catch (Exception ignored) {
                keyFile.delete();
                certFile.delete();
            }
        }

        KeyPairGenerator kpg = KeyPairGenerator.getInstance("RSA");
        kpg.initialize(2048);
        KeyPair pair = kpg.generateKeyPair();
        byte[] cert = buildSelfSignedCert(pair);

        File keyTmp = new File(dir, id + ".key.tmp");
        File certTmp = new File(dir, id + ".cer.tmp");
        writeBytes(keyTmp, pair.getPrivate().getEncoded());
        writeBytes(certTmp, cert);

        if (keyFile.exists() && !keyFile.delete()) throw new IOException("Не удалось обновить ключ подписи");
        if (certFile.exists() && !certFile.delete()) throw new IOException("Не удалось обновить сертификат подписи");
        if (!keyTmp.renameTo(keyFile) || !certTmp.renameTo(certFile)) {
            keyTmp.delete();
            certTmp.delete();
            throw new IOException("Не удалось сохранить ключ подписи");
        }
        return pair;
    }

    static byte[] loadSigningCertificate(Activity act, String pkgName) throws Exception {
        File certFile = new File(signingDirectory(act), signingId(pkgName) + ".cer");
        if (!certFile.isFile()) throw new IOException("Не найден сертификат подписи");
        return readAll(certFile);
    }

    static void writeBytes(File file, byte[] data) throws IOException {
        FileOutputStream out = new FileOutputStream(file);
        try {
            out.write(data);
            out.flush();
            out.getFD().sync();
        } finally {
            out.close();
        }
    }

    static void writeEntry(ZipOutputStream zos, String name, byte[] data, boolean stored, Map<String, String> digests) throws Exception {
        ZipEntry ze = new ZipEntry(name);
        if (stored) {
            ze.setMethod(ZipEntry.STORED);
            ze.setSize(data.length);
            ze.setCompressedSize(data.length);
            CRC32 crc = new CRC32();
            crc.update(data);
            ze.setCrc(crc.getValue());
        } else {
            ze.setMethod(ZipEntry.DEFLATED);
        }
        zos.putNextEntry(ze);
        zos.write(data);
        zos.closeEntry();

        MessageDigest md = MessageDigest.getInstance("SHA-256");
        byte[] d = md.digest(data);
        digests.put(name, Base64.encodeToString(d, Base64.NO_WRAP));
    }

    static void writeRawEntry(ZipOutputStream zos, String name, byte[] data) throws Exception {
        ZipEntry ze = new ZipEntry(name);
        ze.setMethod(ZipEntry.DEFLATED);
        zos.putNextEntry(ze);
        zos.write(data);
        zos.closeEntry();
    }

    static void collectFiles(File dir, List<File> out) {
        File[] list = dir.listFiles();
        if (list == null) return;
        Arrays.sort(list);
        for (File f : list) {
            if (f.isDirectory()) collectFiles(f, out);
            else if (f.isFile()) out.add(f);
        }
    }

    static byte[] readAll(File f) throws IOException {
        ByteArrayOutputStream baos = new ByteArrayOutputStream((int) Math.max(256, f.length()));
        FileInputStream fis = new FileInputStream(f);
        byte[] buf = new byte[16384];
        int n;
        while ((n = fis.read(buf)) > 0) baos.write(buf, 0, n);
        fis.close();
        return baos.toByteArray();
    }

    static void copyFile(File src, File dst) throws IOException {
        FileInputStream in = new FileInputStream(src);
        FileOutputStream out = new FileOutputStream(dst);
        byte[] buf = new byte[16384];
        int n;
        while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
        in.close();
        out.close();
    }

    static byte[] buildManifest(Map<String, String> digests) throws Exception {
        StringBuilder sb = new StringBuilder();
        sb.append("Manifest-Version: 1.0\r\n");
        sb.append("Created-By: ARTEX ApkBuilder\r\n\r\n");
        for (Map.Entry<String, String> e : digests.entrySet()) {
            sb.append("Name: ").append(e.getKey()).append("\r\n");
            sb.append("SHA-256-Digest: ").append(e.getValue()).append("\r\n\r\n");
        }
        return sb.toString().getBytes("UTF-8");
    }

    static byte[] buildSignatureFile(byte[] manifestBytes, Map<String, String> digests) throws Exception {
        MessageDigest md = MessageDigest.getInstance("SHA-256");
        String mfDigest = Base64.encodeToString(md.digest(manifestBytes), Base64.NO_WRAP);
        StringBuilder sb = new StringBuilder();
        sb.append("Signature-Version: 1.0\r\n");
        sb.append("SHA-256-Digest-Manifest: ").append(mfDigest).append("\r\n");
        sb.append("Created-By: ARTEX ApkBuilder\r\n\r\n");
        for (Map.Entry<String, String> e : digests.entrySet()) {
            String section = "Name: " + e.getKey() + "\r\nSHA-256-Digest: " + e.getValue() + "\r\n\r\n";
            md.reset();
            String sd = Base64.encodeToString(md.digest(section.getBytes("UTF-8")), Base64.NO_WRAP);
            sb.append("Name: ").append(e.getKey()).append("\r\n");
            sb.append("SHA-256-Digest: ").append(sd).append("\r\n\r\n");
        }
        return sb.toString().getBytes("UTF-8");
    }



    // ---------- ChaCha20 шифрование ресурсов и скриптов ----------
    static final byte[] PAK_KEY = new byte[]{
        0x41, 0x52, 0x54, 0x45, 0x58, 0x2d, 0x50, 0x4f,
        0x43, 0x4b, 0x45, 0x54, 0x2d, 0x4e, 0x4f, 0x44,
        0x45, 0x53, 0x2d, 0x53, 0x45, 0x43, 0x55, 0x52,
        0x45, 0x2d, 0x32, 0x30, 0x32, 0x36, 0x21, 0x2a
    };

    static void qr(int[] s, int a, int b, int c, int d) {
        s[a] += s[b]; s[d] = Integer.rotateLeft(s[d] ^ s[a], 16);
        s[c] += s[d]; s[b] = Integer.rotateLeft(s[b] ^ s[c], 12);
        s[a] += s[b]; s[d] = Integer.rotateLeft(s[d] ^ s[a], 8);
        s[c] += s[d]; s[b] = Integer.rotateLeft(s[b] ^ s[c], 7);
    }

    static byte[] xorChaCha20(byte[] data, byte[] nonce) {
        int[] base = new int[16];
        base[0] = 0x61707865; base[1] = 0x3320646e; base[2] = 0x79622d32; base[3] = 0x6b206574;
        for (int i = 0; i < 8; i++) base[4 + i] = i32(PAK_KEY, i * 4);
        base[13] = i32(nonce, 0); base[14] = i32(nonce, 4); base[15] = i32(nonce, 8);
        byte[] out = new byte[data.length];
        int[] st = new int[16];
        byte[] blk = new byte[64];
        int ctr = 0;
        for (int off = 0; off < data.length; off += 64) {
            base[12] = ctr++;
            System.arraycopy(base, 0, st, 0, 16);
            for (int r = 0; r < 10; r++) {
                qr(st, 0, 4, 8, 12); qr(st, 1, 5, 9, 13); qr(st, 2, 6, 10, 14); qr(st, 3, 7, 11, 15);
                qr(st, 0, 5, 10, 15); qr(st, 1, 6, 11, 12); qr(st, 2, 7, 8, 13); qr(st, 3, 4, 9, 14);
            }
            for (int i = 0; i < 16; i++) put32(blk, i * 4, st[i] + base[i]);
            int n = Math.min(64, data.length - off);
            for (int i = 0; i < n; i++) out[off + i] = (byte) (data[off + i] ^ blk[i]);
        }
        return out;
    }

    static byte[] encryptWithHeader(String magic, byte[] data, SecureRandom rng) throws Exception {
        byte[] hdr = magic.getBytes("US-ASCII");
        byte[] nonce = new byte[12];
        rng.nextBytes(nonce);
        byte[] enc = xorChaCha20(data, nonce);
        return concat(hdr, nonce, enc);
    }

    // ---------- Патчер бинарного AndroidManifest.xml (AXML ResStringPool) ----------
    static int u16(byte[] b, int o) { return (b[o] & 0xFF) | ((b[o + 1] & 0xFF) << 8); }
    static int i32(byte[] b, int o) {
        return (b[o] & 0xFF) | ((b[o + 1] & 0xFF) << 8) | ((b[o + 2] & 0xFF) << 16) | ((b[o + 3] & 0xFF) << 24);
    }
    static void put16(byte[] b, int o, int v) { b[o] = (byte) v; b[o + 1] = (byte) (v >> 8); }
    static void put32(byte[] b, int o, int v) {
        b[o] = (byte) v; b[o + 1] = (byte) (v >> 8); b[o + 2] = (byte) (v >> 16); b[o + 3] = (byte) (v >> 24);
    }

    static byte[] patchManifestAxml(byte[] axml, String appLabel, String pkgName, String verName) throws Exception {
        if (axml.length < 36 || u16(axml, 0) != 0x0003) return axml;
        int spOff = u16(axml, 2);
        if (spOff + 28 > axml.length || u16(axml, spOff) != 0x0001) return axml;

        int spHdr = u16(axml, spOff + 2);
        int spSize = i32(axml, spOff + 4);
        int strCnt = i32(axml, spOff + 8);
        int styCnt = i32(axml, spOff + 12);
        int flags = i32(axml, spOff + 16);
        int strStart = i32(axml, spOff + 20);
        int styStart = i32(axml, spOff + 24);
        boolean isUtf8 = (flags & 0x0100) != 0;
        int newFlags = flags & ~1; // сбрасываем SORTED_FLAG

        String[] strs = new String[strCnt];
        for (int i = 0; i < strCnt; i++) {
            int rel = i32(axml, spOff + spHdr + i * 4);
            int p = spOff + strStart + rel;
            String val;
            if (isUtf8) {
                int c = axml[p++] & 0xFF;
                if ((c & 0x80) != 0) p++;
                int bl = axml[p++] & 0xFF;
                if ((bl & 0x80) != 0) bl = ((bl & 0x7F) << 8) | (axml[p++] & 0xFF);
                val = new String(axml, p, bl, "UTF-8");
            } else {
                int c = u16(axml, p); p += 2;
                if ((c & 0x8000) != 0) { c = ((c & 0x7FFF) << 16) | u16(axml, p); p += 2; }
                val = new String(axml, p, c * 2, "UTF-16LE");
            }
            if ("com.artemforand.artex".equals(val) && pkgName != null && !pkgName.isEmpty()) val = pkgName;
            else if ("ARTEX".equals(val) && appLabel != null && !appLabel.isEmpty()) val = appLabel;
            else if ("2.3".equals(val) && verName != null && !verName.isEmpty()) val = verName;
            else if ("android.permission.WRITE_EXTERNAL_STORAGE".equals(val)) val = "com.artex.NO_PERMISSION";
            strs[i] = val;
        }

        ByteArrayOutputStream sdata = new ByteArrayOutputStream();
        int[] offs = new int[strCnt];
        for (int i = 0; i < strCnt; i++) {
            offs[i] = sdata.size();
            String st = strs[i];
            if (isUtf8) {
                int c = st.length();
                byte[] b = st.getBytes("UTF-8");
                if (c >= 0x80) { sdata.write(0x80 | (c >> 8)); sdata.write(c & 0xFF); } else sdata.write(c);
                if (b.length >= 0x80) { sdata.write(0x80 | (b.length >> 8)); sdata.write(b.length & 0xFF); } else sdata.write(b.length);
                sdata.write(b);
                sdata.write(0);
            } else {
                byte[] b = st.getBytes("UTF-16LE");
                int c = b.length / 2;
                if (c >= 0x8000) {
                    byte[] lh = new byte[4];
                    put16(lh, 0, 0x8000 | (c >> 16));
                    put16(lh, 2, c & 0xFFFF);
                    sdata.write(lh);
                } else {
                    sdata.write(c & 0xFF);
                    sdata.write((c >> 8) & 0xFF);
                }
                sdata.write(b);
                sdata.write(0);
                sdata.write(0);
            }
        }
        while ((sdata.size() & 3) != 0) sdata.write(0);

        byte[] strBytes = sdata.toByteArray();
        int styleBytesLen = styCnt > 0 ? (spSize - styStart) : 0;
        int newStrStart = spHdr + 4 * (strCnt + styCnt);
        int newStyStart = styCnt > 0 ? (newStrStart + strBytes.length) : 0;
        int newSpSize = newStrStart + strBytes.length + styleBytesLen;
        int tailLen = axml.length - (spOff + spSize);
        int newTotal = spOff + newSpSize + tailLen;

        byte[] out = new byte[newTotal];
        System.arraycopy(axml, 0, out, 0, spOff);
        put32(out, 4, newTotal);
        System.arraycopy(axml, spOff, out, spOff, spHdr);
        put32(out, spOff + 4, newSpSize);
        put32(out, spOff + 16, newFlags);
        put32(out, spOff + 20, newStrStart);
        put32(out, spOff + 24, newStyStart);
        for (int i = 0; i < strCnt; i++) put32(out, spOff + spHdr + i * 4, offs[i]);
        if (styCnt > 0) {
            System.arraycopy(axml, spOff + spHdr + 4 * strCnt, out, spOff + spHdr + 4 * strCnt, 4 * styCnt);
        }
        System.arraycopy(strBytes, 0, out, spOff + newStrStart, strBytes.length);
        if (styleBytesLen > 0) {
            System.arraycopy(axml, spOff + styStart, out, spOff + newStyStart, styleBytesLen);
        }
        System.arraycopy(axml, spOff + spSize, out, spOff + newSpSize, tailLen);
        return out;
    }

    // ---------- ASN.1 DER генератор X.509 сертификата и PKCS#7 SignedData ----------
    static byte[] buildSelfSignedCert(KeyPair kp) throws Exception {
        byte[] serial = derInt(BigInteger.valueOf(System.currentTimeMillis() & 0x7FFFFFFFL).add(BigInteger.ONE).toByteArray());
        byte[] sigAlg = derSeq(concat(derOid(new int[]{1, 2, 840, 113549, 1, 1, 11}), derNull())); // sha256WithRSAEncryption
        byte[] dn = derSeq(derSet(derSeq(concat(derOid(new int[]{2, 5, 4, 3}), derUtf8("ARTEX")))));
        byte[] validity = derSeq(concat(derUtc("200101000000Z"), derUtc("490101000000Z")));
        byte[] spki = kp.getPublic().getEncoded();

        byte[] tbs = derSeq(concat(
            derTag(0xA0, derInt(new byte[]{2})),
            serial,
            sigAlg,
            dn,
            validity,
            dn,
            spki
        ));

        Signature sig = Signature.getInstance("SHA256withRSA");
        sig.initSign(kp.getPrivate());
        sig.update(tbs);
        byte[] sigBytes = sig.sign();

        return derSeq(concat(tbs, sigAlg, derBitString(sigBytes)));
    }

    static byte[] buildPkcs7(byte[] sfBytes, PrivateKey priv, byte[] certDer) throws Exception {
        Signature sig = Signature.getInstance("SHA256withRSA");
        sig.initSign(priv);
        sig.update(sfBytes);
        byte[] signature = sig.sign();

        byte[] sha256Alg = derSeq(concat(derOid(new int[]{2, 16, 840, 1, 101, 3, 4, 2, 1}), derNull()));
        byte[] rsaAlg = derSeq(concat(derOid(new int[]{1, 2, 840, 113549, 1, 1, 1}), derNull()));
        byte[] dataOid = derOid(new int[]{1, 2, 840, 113549, 1, 7, 1});
        byte[] signedDataOid = derOid(new int[]{1, 2, 840, 113549, 1, 7, 2});

        byte[] dn = derSeq(derSet(derSeq(concat(derOid(new int[]{2, 5, 4, 3}), derUtf8("ARTEX")))));
        // Достаём serial из certDer не нужно, если использовать тот же serial? Лучше извлечь serial прямо из X509Certificate!
        CertificateFactory cf = CertificateFactory.getInstance("X.509");
        X509Certificate cert = (X509Certificate) cf.generateCertificate(new ByteArrayInputStream(certDer));
        byte[] issuerAndSerial = derSeq(concat(dn, derInt(cert.getSerialNumber().toByteArray())));

        byte[] signerInfo = derSeq(concat(
            derInt(new byte[]{1}),
            issuerAndSerial,
            sha256Alg,
            rsaAlg,
            derOctet(signature)
        ));

        byte[] signedData = derSeq(concat(
            derInt(new byte[]{1}),
            derSet(sha256Alg),
            derSeq(dataOid),
            derTag(0xA0, certDer),
            derSet(signerInfo)
        ));

        return derSeq(concat(signedDataOid, derTag(0xA0, signedData)));
    }

    static byte[] derTag(int tag, byte[] content) {
        byte[] len = derLen(content.length);
        byte[] out = new byte[1 + len.length + content.length];
        out[0] = (byte) tag;
        System.arraycopy(len, 0, out, 1, len.length);
        System.arraycopy(content, 0, out, 1 + len.length, content.length);
        return out;
    }

    static byte[] derSeq(byte[] c) { return derTag(0x30, c); }
    static byte[] derSet(byte[] c) { return derTag(0x31, c); }
    static byte[] derInt(byte[] b) { return derTag(0x02, b); }
    static byte[] derOctet(byte[] b) { return derTag(0x04, b); }
    static byte[] derNull() { return new byte[]{0x05, 0x00}; }
    static byte[] derUtf8(String s) throws Exception { return derTag(0x0C, s.getBytes("UTF-8")); }
    static byte[] derUtc(String s) throws Exception { return derTag(0x17, s.getBytes("US-ASCII")); }

    static byte[] derBitString(byte[] b) {
        byte[] out = new byte[b.length + 1];
        out[0] = 0;
        System.arraycopy(b, 0, out, 1, b.length);
        return derTag(0x03, out);
    }

    static byte[] derOid(int[] oid) {
        ByteArrayOutputStream b = new ByteArrayOutputStream();
        b.write(oid[0] * 40 + oid[1]);
        for (int i = 2; i < oid.length; i++) {
            int v = oid[i];
            if (v == 0) { b.write(0); continue; }
            byte[] tmp = new byte[5];
            int k = 0;
            while (v > 0) {
                int part = (v & 0x7F) | (k > 0 ? 0x80 : 0);
                tmp[k++] = (byte) part;
                v >>>= 7;
            }
            for (int j = k - 1; j >= 0; j--) b.write(tmp[j]);
        }
        return derTag(0x06, b.toByteArray());
    }

    static byte[] derLen(int n) {
        if (n < 128) return new byte[]{(byte) n};
        if (n < 256) return new byte[]{(byte) 0x81, (byte) n};
        if (n < 65536) return new byte[]{(byte) 0x82, (byte) (n >> 8), (byte) n};
        return new byte[]{(byte) 0x83, (byte) (n >> 16), (byte) (n >> 8), (byte) n};
    }

    static byte[] concat(byte[]... parts) {
        int tot = 0;
        for (byte[] p : parts) tot += p.length;
        byte[] out = new byte[tot];
        int off = 0;
        for (byte[] p : parts) {
            System.arraycopy(p, 0, out, off, p.length);
            off += p.length;
        }
        return out;
    }
}

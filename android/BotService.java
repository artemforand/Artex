package com.pocketnodes;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;

public class BotService extends Service {
    static final int ID = 4242;
    static final String CH = "artex_bot";
    static final String ACT_STOP = "com.pocketnodes.BOT_STOP";

    PowerManager.WakeLock wake;
    WifiManager.WifiLock wifi;

    static Notification build(Context c, String title, String text) {
        if (Build.VERSION.SDK_INT >= 26) {
            NotificationManager nm = (NotificationManager) c.getSystemService(Context.NOTIFICATION_SERVICE);
            if (nm != null) {
                nm.createNotificationChannel(new NotificationChannel(CH, "ARTEX Bot", NotificationManager.IMPORTANCE_LOW));
            }
        }
        Notification.Builder b;
        if (Build.VERSION.SDK_INT >= 26) b = new Notification.Builder(c, CH);
        else b = new Notification.Builder(c);
        int fl = Build.VERSION.SDK_INT >= 23 ? PendingIntent.FLAG_IMMUTABLE : 0;
        Intent open = new Intent(c, MainActivity.class);
        open.setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        PendingIntent pi = PendingIntent.getActivity(c, 0, open, fl);
        Intent stop = new Intent(c, BotService.class);
        stop.setAction(ACT_STOP);
        PendingIntent ps = PendingIntent.getService(c, 1, stop, fl);
        b.setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentTitle(title)
            .setContentText(text)
            .setOngoing(true)
            .setContentIntent(pi);
        b.addAction(android.R.drawable.ic_menu_close_clear_cancel, "Стоп", ps);
        return b.build();
    }

    static void begin(Context c, String title, String text) {
        try {
            Intent i = new Intent(c, BotService.class);
            i.putExtra("title", title);
            i.putExtra("text", text);
            if (Build.VERSION.SDK_INT >= 26) c.startForegroundService(i);
            else c.startService(i);
        } catch (Throwable ignored) { }
    }

    static void end(Context c) {
        try {
            c.stopService(new Intent(c, BotService.class));
        } catch (Throwable ignored) { }
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent != null && ACT_STOP.equals(intent.getAction())) {
            MainActivity.stopBotFromService();
            stopForeground(true);
            stopSelf();
            return START_NOT_STICKY;
        }
        String title = intent != null ? intent.getStringExtra("title") : null;
        String text = intent != null ? intent.getStringExtra("text") : null;
        if (title == null) title = "ARTEX Bot";
        if (text == null) text = "Работает в фоне";
        startForeground(ID, build(this, title, text));
        try {
            if (wake == null) {
                PowerManager pm = (PowerManager) getSystemService(POWER_SERVICE);
                if (pm != null) wake = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "ARTEX:BotService");
            }
            if (wake != null && !wake.isHeld()) wake.acquire();
        } catch (Throwable ignored) { }
        try {
            if (wifi == null) {
                WifiManager wm = (WifiManager) getApplicationContext().getSystemService(WIFI_SERVICE);
                if (wm != null) wifi = wm.createWifiLock(WifiManager.WIFI_MODE_FULL, "ARTEX:BotWifi");
            }
            if (wifi != null && !wifi.isHeld()) wifi.acquire();
        } catch (Throwable ignored) { }
        return START_NOT_STICKY;
    }

    @Override public void onDestroy() {
        try { if (wake != null && wake.isHeld()) wake.release(); } catch (Throwable ignored) { }
        try { if (wifi != null && wifi.isHeld()) wifi.release(); } catch (Throwable ignored) { }
        try {
            NotificationManager nm = (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
            if (nm != null) nm.cancel(ID); // чтобы не оставалось «зависшего» уведомления после остановки
        } catch (Throwable ignored) { }
        super.onDestroy();
    }

    @Override public IBinder onBind(Intent intent) { return null; }
}

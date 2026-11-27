package phx;

import android.app.Activity;
import android.content.Intent;
import android.os.Handler;
import android.os.Looper;

/** Opens Sleepy's native settings activity from the Discord UI. */
public final class Sleepy {
    private Sleepy() {}

    public static void openSettings(final Object owner) {
        new Handler(Looper.getMainLooper()).post(new Runnable() {
            public void run() {
                try {
                    Activity a = Picker.findActivity(owner);
                    if (a == null) return;
                    Intent intent = new Intent();
                    intent.setClassName(a, "dev.sleepy.discord.SleepySettingsActivity");
                    a.startActivity(intent);
                } catch (Throwable ignored) {
                }
            }
        });
    }
}

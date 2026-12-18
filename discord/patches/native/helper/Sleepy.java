package phx;

import android.app.Activity;
import android.content.Intent;
import android.os.Handler;
import android.os.Looper;
import java.lang.reflect.Field;

/** Opens Sleepy's native settings activity from the Discord UI. */
public final class Sleepy {
    private Sleepy() {}

    public static void openSettings(final Object owner) {
        new Handler(Looper.getMainLooper()).post(new Runnable() {
            public void run() {
                try {
                    Activity a = findActivity(owner);
                    if (a == null) return;
                    Intent intent = new Intent();
                    intent.setClassName(a, "dev.sleepy.discord.SleepySettingsActivity");
                    a.startActivity(intent);
                } catch (Throwable ignored) {
                }
            }
        });
    }

    private static Activity findActivity(Object owner) throws IllegalAccessException {
        for (Class<?> c = owner.getClass(); c != null; c = c.getSuperclass()) {
            for (Field f : c.getDeclaredFields()) {
                if (Activity.class.isAssignableFrom(f.getType())) {
                    f.setAccessible(true);
                    Object v = f.get(owner);
                    if (v != null) return (Activity) v;
                }
            }
        }
        return null;
    }
}

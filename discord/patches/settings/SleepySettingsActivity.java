package dev.sleepy.discord;

import android.app.Activity;
import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.system.Os;
import android.text.InputType;
import android.util.Log;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.widget.Button;
import android.text.InputFilter;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Switch;
import android.widget.TextView;
import android.widget.Toast;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.util.concurrent.atomic.AtomicReferenceArray;
import org.json.JSONObject;

/**
 * Sleepy mod settings; writes quiet.json in Discord's private files directory.
 *
 * <p>This activity runs in the {@code :sleepy} process. It deliberately uses
 * platform widgets and does not touch Discord's Application state, so it still
 * works when MainApplication.onCreate returns early in that process. The page
 * is AMOLED black with Discord's dark palette; it is not a Discord-native
 * page, but it keeps the app's look without a webview or a second runtime.
 */
public final class SleepySettingsActivity extends Activity {
    /** Published by the Rust sink in the main process; zero until the bridge starts. */
    public static volatile int nativeCosmeticFlags;

    private static final int BG = 0xFF000000;
    private static final int CARD = 0xFF0B0B0C;
    private static final int FIELD = 0xFF1E1F22;
    private static final int TEXT = 0xFFF2F3F5;
    private static final int MUTED = 0xFFB5BAC1;
    private static final int ACCENT = 0xFF5865F2;
    private static final int TRACK_OFF = 0xFF4E5058;

    /** 0 unknown, 1 on, 2 off. Read once per process; restart to apply. */
    private static volatile int systemFontState;
    private static volatile Typeface googleSans;
    private static final AtomicReferenceArray<Typeface> STYLED =
            new AtomicReferenceArray<>(32);

    private boolean declutterUi;
    private boolean blockAnalytics;
    private boolean noHaptics;
    private boolean clearUrls;
    private boolean hidePendingCounts;
    private boolean silentTyping;
    private boolean hideServerTags;
    private boolean hideProfileDecorations;
    private boolean systemFont;
    private String silenceUsers;
    private String blockStickers;

    private Switch declutterToggle;
    private Switch analyticsToggle;
    private Switch hapticsToggle;
    private Switch clearUrlsToggle;
    private Switch pendingToggle;
    private Switch silentTypingToggle;
    private Switch serverTagsToggle;
    private Switch decorationsToggle;
    private Switch fontToggle;
    private EditText silenceField;
    private EditText stickersField;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().setStatusBarColor(BG);
        getWindow().setNavigationBarColor(BG);
        load();

        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(BG);
        scroll.setFillViewport(true);
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setGravity(Gravity.TOP);
        box.setPadding(dp(20), dp(28), dp(20), dp(32));
        scroll.addView(box);

        TextView title = new TextView(this);
        title.setText("Sleepy");
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 30);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setTextColor(TEXT);
        box.addView(title);

        TextView note = new TextView(this);
        note.setText("Native filters. Restart Discord to apply a change.");
        note.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
        note.setTextColor(MUTED);
        note.setPadding(0, dp(6), 0, dp(18));
        box.addView(note);

        LinearLayout privacy = section(box, "Privacy");
        analyticsToggle = addSwitch(
                privacy,
                "Block analytics requests",
                "Drop analytics, shop, quest and promotion endpoints.",
                blockAnalytics);
        hapticsToggle = addSwitch(
                privacy,
                "Disable haptics",
                "Hide haptic UI feedback props.",
                noHaptics);

        LinearLayout interfaceCard = section(box, "Interface");
        declutterToggle = addSwitch(
                interfaceCard,
                "Declutter promotional UI",
                "Hide upsells, promo rows, boosts and shop tabs. Settings and names stay.",
                declutterUi);
        serverTagsToggle = addSwitch(
                interfaceCard,
                "Hide server tags",
                "Remove server and clan tags from users and profiles.",
                hideServerTags);
        decorationsToggle = addSwitch(
                interfaceCard,
                "Hide profile decorations",
                "Remove avatar decorations, nameplates, effects and frames.",
                hideProfileDecorations);
        silentTypingToggle = addSwitch(
                interfaceCard,
                "Silent typing",
                "Do not send typing indicators to other people.",
                silentTyping);
        clearUrlsToggle = addSwitch(
                interfaceCard,
                "Clear tracking links",
                "Strip tracking parameters from links in messages.",
                clearUrls);
        pendingToggle = addSwitch(
                interfaceCard,
                "Hide pending counts",
                "Hide the friend and message request badges. The requests stay listed.",
                hidePendingCounts);
        fontToggle = addSwitch(
                interfaceCard,
                "Use Google Sans",
                "Draw Discord text with Google Sans instead of gg sans.",
                systemFont);

        LinearLayout messages = section(box, "Messages");
        silenceField = addList(
                messages,
                "Silenced user IDs",
                "Hide messages from these users.",
                silenceUsers);
        stickersField = addList(
                messages,
                "Blocked sticker IDs",
                "Remove these stickers from messages, and hide sticker-only messages.",
                blockStickers);

        Button save = new Button(this);
        save.setText("Save");
        save.setAllCaps(false);
        save.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        save.setTextColor(Color.WHITE);
        save.setBackground(rounded(ACCENT, 10));
        save.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                save();
            }
        });
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        params.topMargin = dp(12);
        box.addView(save, params);

        setContentView(scroll);
    }

    private LinearLayout section(LinearLayout parent, String text) {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(rounded(CARD, 18));
        card.setPadding(dp(16), dp(6), dp(16), dp(6));
        TextView heading = new TextView(this);
        heading.setText(text);
        heading.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        heading.setTextColor(MUTED);
        heading.setAllCaps(true);
        heading.setLetterSpacing(0.08f);
        heading.setPadding(dp(4), dp(12), 0, dp(2));
        card.addView(heading);
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        params.bottomMargin = dp(12);
        parent.addView(card, params);
        return card;
    }

    private Switch addSwitch(
            LinearLayout parent, String label, String description, boolean checked) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(0, dp(12), 0, dp(12));
        LinearLayout text = new LinearLayout(this);
        text.setOrientation(LinearLayout.VERTICAL);
        TextView title = new TextView(this);
        title.setText(label);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        title.setTextColor(TEXT);
        TextView sub = new TextView(this);
        sub.setText(description);
        sub.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        sub.setTextColor(MUTED);
        sub.setPadding(0, dp(2), dp(12), 0);
        text.addView(title);
        text.addView(sub);
        Switch toggle = new Switch(this);
        toggle.setChecked(checked);
        toggle.setThumbTintList(ColorStateList.valueOf(Color.WHITE));
        toggle.setTrackTintList(new ColorStateList(
                new int[][] {new int[] {android.R.attr.state_checked}, new int[] {}},
                new int[] {ACCENT, TRACK_OFF}));
        row.addView(text, new LinearLayout.LayoutParams(
                0, LinearLayout.LayoutParams.WRAP_CONTENT, 1.0f));
        row.addView(toggle);
        parent.addView(row);
        return toggle;
    }

    private EditText addList(LinearLayout parent, String label, String description, String value) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.VERTICAL);
        row.setPadding(0, dp(12), 0, dp(12));
        TextView title = new TextView(this);
        title.setText(label);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        title.setTextColor(TEXT);
        TextView sub = new TextView(this);
        sub.setText(description);
        sub.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        sub.setTextColor(MUTED);
        sub.setPadding(0, dp(2), 0, dp(6));
        EditText field = new EditText(this);
        field.setText(value);
        field.setHint("IDs separated by spaces");
        field.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
        field.setTextColor(TEXT);
        field.setHintTextColor(0xFF949BA4);
        field.setBackground(rounded(FIELD, 10));
        field.setPadding(dp(12), dp(10), dp(12), dp(10));
        field.setMinLines(2);
        // Text, not a number pad: the list is several ids separated by spaces.
        field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE);
        field.setFilters(new InputFilter[] { new InputFilter.LengthFilter(65536) });
        row.addView(title);
        row.addView(sub);
        row.addView(field);
        parent.addView(row);
        return field;
    }

    private GradientDrawable rounded(int color, int radiusDp) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(color);
        drawable.setCornerRadius(dp(radiusDp));
        return drawable;
    }

    private void load() {
        JSONObject json = read(this);
        declutterUi = json.optBoolean("declutterUi", true);
        blockAnalytics = json.optBoolean("blockAnalytics", true);
        noHaptics = json.optBoolean("noHaptics", false);
        clearUrls = json.optBoolean("clearUrls", true);
        hidePendingCounts = json.optBoolean("hidePendingCounts", true);
        silentTyping = json.optBoolean("silentTyping", true);
        hideServerTags = json.optBoolean("hideServerTags", true);
        hideProfileDecorations = json.optBoolean("hideProfileDecorations", true);
        systemFont = json.optBoolean("systemFont", true);
        silenceUsers = json.optString("silenceUsers", "");
        blockStickers = json.optString("blockStickers", "");
    }

    private static JSONObject read(Context context) {
        try (InputStream in = context.openFileInput("quiet.json")) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buffer = new byte[512];
            int n;
            while ((n = in.read(buffer)) > 0) {
                out.write(buffer, 0, n);
                if (out.size() > 1 << 20) throw new IOException("quiet.json is too large");
            }
            return new JSONObject(out.toString("UTF-8"));
        } catch (Exception ignored) {
            return new JSONObject();
        }
    }

    /**
     * The native host's Typeface resolver calls this before its own lookup. A
     * null result keeps gg sans; a Typeface uses Google Sans instead.
     *
     * <p>The class lives in the extra settings dex, which the app class loader reads on
     * every process start. The setting is read once, like the other filters.
     */
    public static Typeface systemFontTypeface(
            Context context, String family, int style, boolean italic) {
        if (context == null || family == null) {
            return null;
        }
        // Keep monospace, code and icon families. The body family is
        // "gg sans" or "ggsans"; its style variants keep the same prefix.
        if (!(family.regionMatches(true, 0, "gg sans", 0, 7)
                || family.regionMatches(true, 0, "ggsans", 0, 6))) {
            return null;
        }
        String lower = family.length() > 7 ? family.toLowerCase(java.util.Locale.ROOT) : "";
        if (lower.contains("mono")
                || lower.contains("emoji")
                || lower.contains("icon")) {
            return null;
        }
        int state = systemFontState;
        if (state == 0) {
            state = read(context).optBoolean("systemFont", true) ? 1 : 2;
            systemFontState = state;
            if (state == 1) {
                Log.i("PhoenixJS", "quiet: system font active");
            }
        }
        if (state != 1) {
            return null;
        }
        Typeface base = googleSans();
        if (base == null) {
            return null;
        }
        // Callers pass CSS weights (400..800), not Android Typeface style
        // flags (0..3). Normalize both forms before bucketing.
        int weight = style >= 100
                ? Math.min(1000, Math.max(100, style))
                : (((style & Typeface.BOLD) != 0) ? 700 : 400);
        int bucket = weight / 100;
        int key = (bucket << 1) | (italic ? 1 : 0);
        Typeface styled = STYLED.get(key);
        if (styled == null) {
            // Two render threads may race here; both results are equivalent,
            // and the first one to land is kept.
            Typeface created;
            if (android.os.Build.VERSION.SDK_INT >= 28) {
                created = Typeface.create(base, weight, italic);
            } else {
                created = Typeface.create(base,
                        (weight >= 600 ? Typeface.BOLD : 0)
                                | (italic ? Typeface.ITALIC : 0));
            }
            if (STYLED.compareAndSet(key, null, created)) {
                styled = created;
            } else {
                styled = STYLED.get(key);
            }
        }
        return styled;
    }

    /**
     * Pixel ships Google Sans under /product/fonts. Load the smaller static
     * family first; the variable Flex file is the fallback.
     */
    private static volatile boolean googleSansMissing;

    private static Typeface googleSans() {
        if (googleSansMissing) {
            return null;
        }
        Typeface cached = googleSans;
        if (cached != null) {
            return cached;
        }
        String[] paths = {
            "/product/fonts/GoogleSans-Regular.ttf",
            "/product/fonts/GoogleSansFlex-Regular.ttf",
            "/system/fonts/GoogleSans-Regular.ttf",
            "/system/fonts/GoogleSansFlex-Regular.ttf",
        };
        for (String path : paths) {
            File file = new File(path);
            if (!file.isFile() || !file.canRead()) {
                continue;
            }
            try {
                Typeface loaded = Typeface.createFromFile(file);
                if (loaded != null) {
                    googleSans = loaded;
                    Log.i("PhoenixJS", "quiet: Google Sans loaded");
                    return loaded;
                }
            } catch (RuntimeException ignored) {
                // Try the next candidate.
            }
        }
        googleSansMissing = true;
        Log.w("PhoenixJS", "quiet: Google Sans font not found");
        return null;
    }

    /**
     * Write quiet.json atomically: the filters must never see a half-written
     * file. The temporary file stays in the same directory, so renameTo() is
     * a single rename(2) and replaces the previous file.
     */
    private void save() {
        // Start from the file so keys this page does not show, such as
        // serverBoost, survive a save.
        JSONObject json = read(this);
        try {
            json.put("declutterUi", declutterToggle.isChecked());
            json.put("blockAnalytics", analyticsToggle.isChecked());
            json.put("noHaptics", hapticsToggle.isChecked());
            json.put("clearUrls", clearUrlsToggle.isChecked());
            json.put("hidePendingCounts", pendingToggle.isChecked());
            json.put("silentTyping", silentTypingToggle.isChecked());
            json.put("hideServerTags", serverTagsToggle.isChecked());
            json.put("hideProfileDecorations", decorationsToggle.isChecked());
            json.put("systemFont", fontToggle.isChecked());
            json.put("silenceUsers", silenceField.getText().toString());
            json.put("blockStickers", stickersField.getText().toString());
            byte[] bytes = (json.toString() + "\n").getBytes("UTF-8");
            if (bytes.length > (1 << 20)) {
                throw new java.io.IOException("quiet.json is too large");
            }
            File temp = getFileStreamPath("quiet.json.tmp");
            java.io.FileOutputStream out = openFileOutput("quiet.json.tmp", MODE_PRIVATE);
            try {
                Os.fchmod(out.getFD(), 0600);
                out.write(bytes);
                out.getFD().sync();
            } finally {
                out.close();
            }
            if (!temp.renameTo(getFileStreamPath("quiet.json"))) {
                throw new java.io.IOException("could not replace quiet.json");
            }
            Toast.makeText(this, "Saved. Restart Discord to apply.", Toast.LENGTH_SHORT).show();
        } catch (Exception error) {
            File stale = getFileStreamPath("quiet.json.tmp");
            if (stale.exists()) stale.delete();
            Toast.makeText(this, "Could not save settings.", Toast.LENGTH_LONG).show();
        }
    }

    private int dp(int value) {
        return Math.round(
                TypedValue.applyDimension(
                        TypedValue.COMPLEX_UNIT_DIP,
                        value,
                        getResources().getDisplayMetrics()));
    }
}

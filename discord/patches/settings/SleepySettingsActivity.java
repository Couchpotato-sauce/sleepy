package dev.sleepy.discord;

import android.app.Activity;
import android.graphics.Color;
import android.os.Bundle;
import android.text.InputType;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Switch;
import android.widget.TextView;
import android.widget.Toast;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.InputStream;
import org.json.JSONObject;

/**
 * Sleepy mod settings; writes quiet.json in Discord's private files directory.
 *
 * <p>This activity runs in the {@code :sleepy} process. It deliberately uses
 * platform widgets and does not touch Discord's Application state, so it still
 * works when MainApplication.onCreate returns early in that process.
 */
public final class SleepySettingsActivity extends Activity {
    private boolean declutterUi;
    private boolean blockAnalytics;
    private boolean noHaptics;
    private boolean clearUrls;
    private boolean hidePendingCounts;
    private boolean toastMessages;
    private String silenceUsers;
    private String blockStickers;

    private Switch declutterToggle;
    private Switch analyticsToggle;
    private Switch hapticsToggle;
    private Switch clearUrlsToggle;
    private Switch pendingToggle;
    private Switch toastToggle;
    private EditText silenceField;
    private EditText stickersField;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        load();
        ScrollView scroll = new ScrollView(this);
        // Discord dark, so the white labels stay readable even on a device
        // running the light system theme.
        scroll.setBackgroundColor(0xFF313338);
        scroll.setFillViewport(true);
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setGravity(Gravity.TOP);
        box.setPadding(dp(24), dp(32), dp(24), dp(32));
        scroll.addView(box);

        TextView title = new TextView(this);
        title.setText("Sleepy");
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 28);
        title.setTextColor(Color.WHITE);
        box.addView(title);

        TextView note = new TextView(this);
        note.setText("Restart Discord to apply a change.");
        note.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
        note.setTextColor(Color.LTGRAY);
        note.setPadding(0, dp(4), 0, dp(12));
        box.addView(note);

        section(box, "Privacy");
        analyticsToggle = addSwitch(box, "Block analytics requests", "Drop analytics, shop and quest endpoints.", blockAnalytics);
        hapticsToggle = addSwitch(box, "Disable haptics", "Drop Discord's vibration host calls.", noHaptics);

        section(box, "Interface");
        declutterToggle = addSwitch(box, "Declutter promotional UI", "Hide promo rows such as Orbs and Wishlist. Settings and names stay.", declutterUi);
        clearUrlsToggle = addSwitch(box, "Clear tracking links", "Strip tracking parameters from links in messages.", clearUrls);
        pendingToggle = addSwitch(box, "Hide pending counts", "Hide the friend and message request badges. The requests stay listed.", hidePendingCounts);

        section(box, "Messages");
        silenceField = addList(box, "Silenced user IDs", "Messages from these users are not shown.", silenceUsers);
        stickersField = addList(box, "Blocked sticker IDs", "Messages from these stickers are hidden.", blockStickers);
        toastToggle = addSwitch(box, "Message notifications", "Show an Android toast for new direct and group messages.", toastMessages);

        Button save = new Button(this);
        save.setText("Save");
        save.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View view) {
                save();
            }
        });
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        params.topMargin = dp(24);
        box.addView(save, params);

        setContentView(scroll);
    }

    private void section(LinearLayout parent, String text) {
        TextView heading = new TextView(this);
        heading.setText(text);
        heading.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        heading.setTextColor(Color.LTGRAY);
        heading.setAllCaps(true);
        heading.setPadding(0, dp(24), 0, dp(4));
        parent.addView(heading);
    }

    private Switch addSwitch(LinearLayout parent, String label, String description, boolean checked) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.VERTICAL);
        row.setPadding(0, dp(12), 0, dp(12));
        TextView title = new TextView(this);
        title.setText(label);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 17);
        title.setTextColor(Color.WHITE);
        TextView sub = new TextView(this);
        sub.setText(description);
        sub.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        sub.setTextColor(Color.LTGRAY);
        Switch toggle = new Switch(this);
        toggle.setChecked(checked);
        toggle.setPadding(0, dp(8), 0, 0);
        row.addView(title);
        row.addView(sub);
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
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 17);
        title.setTextColor(Color.WHITE);
        TextView sub = new TextView(this);
        sub.setText(description);
        sub.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        sub.setTextColor(Color.LTGRAY);
        EditText field = new EditText(this);
        field.setText(value);
        field.setHint("IDs separated by spaces");
        field.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
        field.setTextColor(Color.WHITE);
        field.setHintTextColor(Color.GRAY);
        // Text, not a number pad: the list is several ids separated by spaces.
        field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE);
        row.addView(title);
        row.addView(sub);
        row.addView(field);
        parent.addView(row);
        return field;
    }

    private void load() {
        JSONObject json = read();
        declutterUi = json.optBoolean("declutterUi", true);
        blockAnalytics = json.optBoolean("blockAnalytics", true);
        noHaptics = json.optBoolean("noHaptics", false);
        clearUrls = json.optBoolean("clearUrls", true);
        hidePendingCounts = json.optBoolean("hidePendingCounts", true);
        toastMessages = json.optBoolean("toastNotifications", true);
        silenceUsers = json.optString("silenceUsers", "");
        blockStickers = json.optString("blockStickers", "");
    }

    private JSONObject read() {
        try (InputStream in = openFileInput("quiet.json")) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buffer = new byte[512];
            int n;
            while ((n = in.read(buffer)) > 0) out.write(buffer, 0, n);
            return new JSONObject(out.toString("UTF-8"));
        } catch (Exception ignored) {
            return new JSONObject();
        }
    }

    /**
     * Write quiet.json atomically: the filters must never see a half-written
     * file. The temporary file stays in the same directory, so renameTo() is
     * a single rename(2) and replaces the previous file.
     */
    private void save() {
        JSONObject json = new JSONObject();
        try {
            json.put("declutterUi", declutterToggle.isChecked());
            json.put("blockAnalytics", analyticsToggle.isChecked());
            json.put("noHaptics", hapticsToggle.isChecked());
            json.put("clearUrls", clearUrlsToggle.isChecked());
            json.put("hidePendingCounts", pendingToggle.isChecked());
            json.put("toastNotifications", toastToggle.isChecked());
            json.put("silenceUsers", silenceField.getText().toString());
            json.put("blockStickers", stickersField.getText().toString());
            byte[] bytes = (json.toString() + "\n").getBytes("UTF-8");
            java.io.FileOutputStream out = openFileOutput("quiet.json.tmp", MODE_PRIVATE);
            try {
                out.write(bytes);
                out.getFD().sync();
            } finally {
                out.close();
            }
            File temp = getFileStreamPath("quiet.json.tmp");
            if (!temp.renameTo(getFileStreamPath("quiet.json"))) {
                throw new java.io.IOException("could not replace quiet.json");
            }
            Toast.makeText(this, "Saved. Restart Discord to apply.", Toast.LENGTH_SHORT).show();
        } catch (Exception error) {
            Toast.makeText(this, "Could not save: " + error, Toast.LENGTH_LONG).show();
        }
    }

    private int dp(int value) {
        return Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value, getResources().getDisplayMetrics()));
    }
}

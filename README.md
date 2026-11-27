# Sleepy

Sleepy is a patched Discord client for two targets:

- **Android**: Discord 357.4 Alpha (357204) with a native, QuickJS-free sink,
  privacy patches, an AMOLED Sleepy settings screen and a system-font switch.
  See [`discord/README.md`](discord/README.md).
- **Desktop**: Discord Phoenix 2233 with a native loader, no JavaScript
  plugins, promo/upsell hiding and a system-font switch. See
  [`discord/desktop/README.md`](discord/desktop/README.md).

[`TASKS.md`](TASKS.md) tracks the current requests and delivered work.
[`CLAUDE.md`](CLAUDE.md) holds the daily commands; [`AGENTS.md`](AGENTS.md)
holds the build, signing and review rules.
[`discord/reference/GOOGLE_STYLE.md`](discord/reference/GOOGLE_STYLE.md) is the
documentation style used by the changelog and the reference notes.

The Android build installs over the existing `com.discord` only when Sleepy
Signer on the phone signs it with the AndroidKeyStore key. Do not uninstall the
app; that removes the login and the key.

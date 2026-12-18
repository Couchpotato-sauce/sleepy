# Phone A/B and fixed diagnostics

## Prepare matching builds

1. Start from the same 360205 decoded input, patch suite, installer, account state, network, orientation, video sources, and five settings. Record only the build hashes, switch positions, time, and counts. Keep your session and app data.
2. Use **A** with the corrected sink and **B** with [control.patch](android-blackscreen-control.patch) on top. B returns pass for both routes into the UI sink. It keeps JNI copying and locking, gateway filters, cosmetic configuration, host-call filtering, and the rest of the patch suite. It skips the settings-row listener along with other UI rewrites. Open **Sleepy settings** from Discord's Settings if necessary (it has no launcher icon). A five-switch-off run is a separate test because it still processes settings rows and also changes gateway and Java behavior.
3. For each variant use a separate disposable build tree. Apply the control only to B before rebuilding the sink. Run the normal patch stage. To instrument, decode a disposable trace tree with debug info first (`SLEEPY_DEBUG_INFO=1 discord/scripts/01-decode.sh build/android`), then apply [probe.patch](android-blackscreen-probe.patch) **after** the patch stage and **before** packaging, on both variants. These paths point into the ignored `discord/build/android` tree. A fresh decode can erase the edits. Keep probes out of release builds. The extra work can affect timing.
4. Sign only on the phone with Sleepy Signer. Verify the pinned `CN=sleepy` certificate. Install over `com.discord` with the project installer and replacement mode. Never uninstall or clear app data. Verify versionCode 360205 and restart between settings changes. Reinstall the corrected uninstrumented build after testing.

You can check the optional diffs from the repository root with these read-only commands.

```sh
T=discord/reference
git apply --check --no-index "$T/android-blackscreen-control.patch"
git apply --check --no-index "$T/android-blackscreen-probe.patch"
```

In each **disposable** build tree, use the following order. Names must distinguish A, B and instrumented outputs. Skip the indicated lines for the other variants.

```sh
T=discord/reference
git apply --no-index "$T/android-blackscreen-control.patch"  # B only
discord/tools/build-quiet.sh
discord/scripts/02-patch.sh discord/build/android
git apply --no-index "$T/android-blackscreen-probe.patch"    # Instrumented A and B only
discord/scripts/03-build.sh discord/build/android discord-patched-review
discord/tools/check-no-js.sh discord/build/android/out/discord-patched-review-unsigned.apk
```

Start the fixed-event reader before launching Discord. It accepts only the 41 fixed probe events, known startup and stop diagnostics, and bounded counters from the sink. It omits process identifiers. Do not retain the input, use an unfiltered log dump, capture screenshots, or collect UI data.

```sh
T=discord/reference
"$HOME/.local/opt/platform-tools/adb" logcat -T 1 -v time -s SleepyProbe:I PhoenixJS:I '*:S' | python3 -B "$T/android-blackscreen-watch.py"
```

Confirm `filters loaded` on A and `control loaded` on B. Start with one visible remote tile to make unkeyed event pairs interpretable. The probe records neither view identity nor stream identity. Multi-tile events can overlap. A lost line, a process restart, and an unfinished event are different possibilities.

## Run in priority order

| Priority | Scenario | What to record |
| --- | --- | --- |
| P0 | A, B, then A again. Run ten switches between two calls per build with audio only. Repeat with one live video, then multiple tiles or a share. Return to chat, open the drawer, go back, and rejoin quickly. | Count failures per attempt and seconds to recovery. Separate a blank tile, a frozen last image, a whole black window, and unresponsive controls. Check audio and whether Back or the notification still works. |
| P0 | Repeat the smallest failing case with the same probe on both builds. Include rapid back, exit, and re-entry during a transition. | Note the last fixed events before and after failure. If practical, allow 30 seconds before changing anything. Then try Back, Home, and reopening in that order. Record which first restores the view. |
| P1 | Start or join, accept and decline incoming calls, cancel outgoing calls, and switch during ringing. Exercise prejoin, speaker stage, drawer, mute, camera, activities, and screen share. | Check that controls work, the drawer fills, and chat returns. Note whether failure needs video or a particular direction. |
| P1 | Compare explicit PiP when available with gesture Home. Expand, return via notification, dismiss, rotate, background, and return with the camera on and off. | Track mode change, decor cover, snapshot, the tile handoff, and native attach/clear separately. Check for input loss under a stale cover. |
| P2 | On A, restart with the five switches off, then with your usual settings. Test the replaced settings row and launcher. Repeat the failing path after a cold launch. | Check row routing, haptics, ordinary voice rows, and chat. If both A and B fail, use an otherwise matched minimal client under the same signing and data constraints before blaming stock. |

## Interpret the first divergence

- **Only A fails repeatedly.** Prioritize the UI sink. A persistent `root finish empty` or `root finish nonvisible` on A points to root or layout recovery. An immediate `root attached nonvisible` followed by `root finish visible` can be a same-batch repair. A visible flag alone says nothing about size, ancestors, occlusion, or rendered pixels.
- **Java reports an error.** Correlate `applyOps caught`, `recovery deferred`, `recovery reset`, and `UI filtering off`. A caught exception can escape JNI detection. Check whether a reset is actually accepted. The sink's call log is rate-limited and a repair count does not identify a view.
- **Both fail only in PiP.** Look for `pip exited` and an outstanding `cover added` or `snapshot added` without `hidden` or `faded`. These last events mark invisibility, not completion of physical removal. Check the single-tile case before changing cleanup.
- **Only the video freezes.** Compare `tile visible`, `handoff shown`, `handoff first update`, and `handoff cleared`. Distinguish an image that never clears from a missing new texture update. Pair `clear submitted` with detach result and `texture released`. Check `rebind pending`, the next attach result, and `surface closed`. A true setter result alone cannot prove presentation. `texture framework` and `release inline` follow different ownership paths.
- **UI stops responding.** A repeatable `egl post rejected` or `renderer post rejected` followed by a wait without an end narrows the React path. A begin without an end alone can also mean a blocked worker or incomplete logging. If only native tile events occur, deprioritize the React wait. B still shares the JNI lock and non-UI patches.
- **Neither reproduces.** Report the denominators and build pair. Repeat the uninstrumented pair. Do not infer a cure from one successful run.

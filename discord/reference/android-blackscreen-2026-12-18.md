# Sleepy Android 360205 black-screen review

December 18, 2026 · arm64 · Discord 360.5 Alpha

**The sink can leave real content hidden or detached. The cause of the recurring phone freeze remains open.** No new device evidence was available. All review writes stayed in `/tmp/astra-360205-review/`. The dirty working tree changed independently during the investigation. At the final check its `lib.rs` matched the corrected snapshot `6768b9b8`. **Skip the Rust fixes on that hash.** They are already present.

## Ranked findings

1. **Keep the sink fixes.** On the starting sink, a retained child slot could erase a retiring call view's state before revival. A collapsed wrapper could stay detached when chat replaced its decoration. A reused gap could keep zero dimensions. These failures survived the earlier window-root fixes. Synthetic tests now verify the emitted repairs and the mirror. They establish failure mechanisms without establishing the sequence seen on the phone.
2. **Keep the 360205 decoder and recovery fixes.** Android's new op 12 hands rows to a recycler. Treating it as a full list corrupts the edit base. Rejecting it stops filtering and can strand a prior hide. A leading root reset must stay first during recovery. The all-off settings path could also truncate a batch before a late root. The older 360200 symptom predates the new op.
3. **Run the matched A/B before changing the renderer.** Compare the corrected sink with [control patch](android-blackscreen-control.patch) under identical settings. Use [probe patch](android-blackscreen-probe.patch) on both if needed. The strongest stock leads are the per-tile handoff image, PiP cover cleanup, native clear/rebind completion, and the React renderer's indefinite waits. No capture ties a specific one to the freeze. Keep the existing ownership and release order.

## Validation

- The first 22 new regressions failed on `4476034e`. Two already passed on the concurrent op 12 update. The first fixed snapshot passed 141 tests.
- Three more regressions failed on `02401299`. One additional coverage test passed before and after across all 32 switch combinations and eight call-related identifiers.
- The corrected build passed **145 quiet tests and 6 hook tests**. The control passed **146 quiet tests**. Strict Clippy passed. Both Android 28 arm64 release libraries built and accepted the 360205 host configuration. All 13 probe files assembled individually.
- The existing unsigned APK `56a4f16a…` passed the no-JavaScript check. Its packaged sink matches the decoded library. The isolated release differs from the staged template by 64 bytes. There is no claim of bit-for-bit build reproduction.
- At review time no APK was signed or installed and no ART, display, input, or live PiP verdict was available.

Run `bash discord/tools/build-quiet.sh && discord/tools/check-upgrade.sh` to reproduce the host failures, corrected runs, assembler checks, and native builds in scratch space. See [the phone matrix and stop conditions](android-blackscreen-phone-2026-12-18.md).

## Post-review device update

The phone was connected later on December 18. After fixing the Dex launch gates and the sink's GNU build ID parser, Sleepy Signer installed the corrected APK at `versionCode=360205`; Phoenix launched on `com.discord/.nativeapp.MainActivity`, reached first frame and fully loaded at 1526 ms, loaded `libplg.so` with the matching host build ID, and logged 91 gateway events hooked with no `UI filtering off` lines. This verifies launch and plugin installation only; it does not reproduce or rule out the call-switch freeze. The call-switch, voice-sheet, drawer and PiP matrix above is still pending.

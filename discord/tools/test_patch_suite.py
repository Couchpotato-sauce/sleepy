#!/usr/bin/env python3
"""Check that every Android patch, build script and native plugin has a test.

Reads the current target's patch logs, manifest, native sink sources and
blocklist tables. Every manifest patch id, patch script and quiet.json flag
must be mapped to a concrete check; a new patch or flag without coverage
fails this test. The checks are collected so a version bump reports all
breakages in one pass.

Usage: test_patch_suite.py [build/android]
"""

import importlib.util
import json
import os
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
DISCORD = HERE.parent
PATCHES = DISCORD / "patches"
QUIET_SRC = PATCHES / "native" / "quiet-src" / "src"

# Log files written by scripts/02-patch.sh keyed by their producer.
LOG_FILES = {
    "core": "patch-core.log",
    "blocklist": "patch-blocklist.log",
    "phoenix": "patch-phoenix.log",
    "keychain": "patch-keychain.log",
    "gate": "patch-libapp-gate.log",
    "expiry": "patch-build-expiry.log",
    "sink": "patch-native-sink.log",
    "settings": "patch-settings.log",
    "font": "patch-system-font.log",
}

# Every manifest patch id must appear here with the concrete outcomes that
# prove it applied for this target. Patterns match OK/SKIP/settings log lines.
PATCH_CHECKS = {
    "remove-crash-reporting": [
        ("core", r"CrashReporting\.captureException"),
        ("core", r"RNSentryModuleImpl\.initNativeSdk"),
        ("core", r"NativeCrashReporting loader and JNI entry disarmed"),
        ("core", r"blanked .* Sentry DSN literal|JS Sentry DSN already nulled"),
        ("core", r"WebrtcCrashReporting\.reportWebrtcException"),
        ("core", r"CrashReporting\.libdiscoreEmitRustPanic"),
        ("core", r"no crash-reporting \.so files present|loadNativeLibraries already disarmed|SentryNdk\.loadNativeLibraries -> no-op"),
    ],
    "remove-telemetry": [
        ("core", r"TelemetryRing\.append"),
        ("core", r"TelemetryRing\.init"),
        ("core", r"MetricMonitorModule\.addListener"),
        ("core", r"JankSessionModule\.hydrateLaunchId"),
        ("core", r"JankStatsModule\.startTracking"),
        ("core", r"TTIManagerModule\.trackTTILogged"),
        ("core", r"SystraceModule\.beginEvent"),
        ("core", r"DeviceResourceUsageManagerModule\.getNetworkUsage"),
        ("core", r"ReleaseProfilerModule\.startProfiling"),
        ("core", r"RN devsupport FrameTimingsObserver listener -> no-op"),
        ("core", r"enableTouchLogging"),
    ],
    "strip-phoenix-telemetry": [
        ("phoenix", r"liblibdiscord_wasm_host\.so: external reports host"),
        ("phoenix", r"libapp\.so: external reports host"),
        ("sink", r"gateway anchor"),
        ("sink", r"DT_NEEDED libplg\.so"),
    ],
    "block-attribution-sdks": [
        ("core", r"AppsFlyerLib\.init -> no-op"),
        ("core", r"AppsFlyerLib\.start"),
        ("core", r"AppsFlyerLib\.subscribeForDeepLink"),
        ("core", r"AdsModule\.getGoogleAdvertisingId"),
        ("core", r"InstallReferrerModule\.get"),
    ],
    "harden-privacy": [
        ("core", r"manifest (cleaned|unchanged)"),
        ("core", r"IntentsModule\.canOpenUrlScheme"),
        ("core", r"contacts are not read|Contacts helper|Contacts\.getContactsMap"),
    ],
    "block-network": [
        ("blocklist", r"all 4 stats interceptors"),
        ("blocklist", r"interceptor rebuilt|already rebuilt"),
        ("python", r"blocklist"),
    ],
    "pin-patched-bundle": [
        ("core", r"OTA host moved|OTA bundle already neutralized"),
        ("core", r"ActivityDelegate blocking-OTA path removed"),
    ],
    "strip-monetization": [
        ("core", r"native chat cosmetic flag: getClanTag"),
        ("python", r"blocklist"),
        ("rust", r"hides_server_boost_and_shop_surfaces"),
        ("rust", r"hides_orb_wallet_and_upsell_surfaces_while_keeping_rows"),
        ("rust", r"hides_new_bloat_and_keeps_security_dialogs"),
        ("rust", r"hides_the_nitro_gift_button_and_keeps_gift_pickers"),
    ],
    "remove-spotify": [
        ("core", r"Spotify"),
        ("python", r"blocklist"),
        ("rust", r"blocks_analytics_host_calls"),
    ],
    "startup-cleanup": [
        ("core", r"permanent logcat reader"),
        ("core", r"FrameMetricsAggregator/JankSessionRecorder|native resource/jank monitors"),
        ("core", r"ReleaseProfilerModule\.startProfiling|SystraceModule\.beginEvent"),
        ("core", r"DeviceResourceUsageManagerModule\.getNetworkUsage"),
        ("core", r"exo aliases restored"),
        ("core", r"EmojiCompatInitializer"),
    ],
    "keep-expired-builds": [
        ("expiry", r"libapp\.so: build expiry state (skipped|already skipped)"),
    ],
    "external-browser": [
        ("core", r"EXTERNAL_BROWSER=False - links stay in the in-app tab|browser default already forced to CHROME|openInAppURL already redirected|openInAppURL -> external browser"),
    ],
}

OPTION_COVERAGE = {
    "EXTERNAL_BROWSER": "external-browser",
}

# Script-level checks ensure a script that stops producing its success line
# fails even if a manifest patch is covered only by another script.
SCRIPT_CHECKS = {
    "core": [
        r"CORE DONE: [0-9]+ OK, 0 FAIL",
        r"manifest (cleaned|unchanged)",
    ],
    "blocklist": [
        r"all 4 stats interceptors",
        r"interceptor rebuilt|already rebuilt",
    ],
    "phoenix": [
        r"liblibdiscord_wasm_host\.so: external reports host",
        r"libapp\.so: external reports host",
    ],
    "keychain": [
        r"\[OK\] secure data key|\[OK\].*c\(\) keeps the data key stable",
    ],
    "gate": [
        r"inline access grant",
    ],
    "expiry": [
        r"libapp\.so: build expiry state (skipped|already skipped)",
    ],
    "sink": [
        r"gateway anchor",
        r"DT_NEEDED libplg\.so",
    ],
    "settings": [
        r"classes[0-9]+\.dex",
    ],
    "font": [
        r"\[OK\] font|\[SKIP\] font: the system-font call is already present",
    ],
}

# Every quiet.json flag/list read by quiet-src must have a native test.
PLUGIN_FLAG_TESTS = {
    "declutterUi": [
        "hides_server_boost_and_shop_surfaces",
        "protects_cosmetic_urls_inside_message_content_and_respects_config_flags",
    ],
    "blockAnalytics": [
        "blocks_analytics_host_calls",
        "invoke_config_flags_control_typing_and_analytics",
    ],
    "noHaptics": ["strips_every_haptic_prop"],
    "hidePendingCounts": ["matches_only_the_pending_badges"],
    "silentTyping": ["invoke_config_flags_control_typing_and_analytics"],
    "hideServerTags": [
        "hides_profile_decorations_and_server_tags",
        "server_tags_hide_in_forum_channels_but_not_tag_pickers",
    ],
    "hideProfileDecorations": [
        "hides_profile_decorations_and_server_tags",
        "removes_decoration_nameplate_frame_effect_and_anim_layers_while_protecting_real_media",
    ],
    "serverBoost": ["hides_server_boost_and_shop_surfaces"],
    "clearUrls": ["clears_tracking_parameters", "keeps_punctuation_outside_the_url"],
    "silenceUsers": ["drops_a_silenced_author"],
    "blockStickers": [
        "removes_a_blocked_sticker",
        "drops_a_message_that_only_held_a_blocked_sticker",
    ],
}

# Filter families outside quiet.json flags, each with at least one Rust test.
PLUGIN_FEATURE_TESTS = {
    "call_surface_safety": [
        "call_surface_batches_are_forwarded_untouched",
        "home_activity_panel_and_motion_portal_arrays_do_not_mark_a_call_batch",
        "standalone_call_ids_match_the_batch_and_the_mirror",
    ],
    "child_subset_op12": ["preserves_child_subset_and_keeps_filtering_the_rest_of_the_batch"],
    "decorations": [
        "hides_you_and_profile_cosmetics_while_preserving_profile_banner_and_avatar",
        "removes_decoration_nameplate_frame_effect_and_anim_layers_while_protecting_real_media",
        "hides_profile_card_effects_across_batches_and_protects_real_media_surfaces",
    ],
    "gateway_cosmetics": [
        "strips_decorations_and_server_tags",
        "neutralizes_guild_boost_data",
        "message_delta_keeps_content_and_honors_each_cosmetic_toggle",
    ],
    "gateway_messages": [
        "drops_a_silenced_author",
        "removes_a_blocked_sticker",
        "drops_a_message_that_only_held_a_blocked_sticker",
    ],
    "invoke_filter": ["blocks_analytics_host_calls", "invoke_config_flags_control_typing_and_analytics"],
    "leyline_op11": ["preserves_leyline_op11_while_filtering_the_rest_of_the_batch"],
    "pending_counts": ["matches_only_the_pending_badges"],
    "server_tags": [
        "hides_server_tag_surfaces_and_keeps_management",
        "hides_dm_and_channel_list_tags_and_collapses_gaps",
        "server_tags_hide_in_forum_channels_but_not_tag_pickers",
        "hides_profile_popout_server_tag_while_keeping_username_and_widgets",
    ],
    "sleepy_settings_row": [
        "repurposes_the_phoenix_settings_row",
        "recreated_sleepy_row_id_clears_the_stale_row",
        "all_filters_off_still_rewrites_sleepy_row_without_desync",
    ],
    "ui_declutter": [
        "hides_server_boost_and_shop_surfaces",
        "hides_orb_wallet_and_upsell_surfaces_while_keeping_rows",
        "hides_new_bloat_and_keeps_security_dialogs",
        "hides_profile_dividers_and_composer_voice_controls",
    ],
}


def read_text(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def rust_tests() -> set[str]:
    names = set()
    for path in (QUIET_SRC / "lib.rs", QUIET_SRC / "gateway.rs"):
        text = read_text(path)
        for match in re.finditer(r"#\[test\]\s*\n\s*fn\s+([A-Za-z0-9_]+)", text):
            names.add(match.group(1))
    return names


def config_keys(source: str) -> set[str]:
    return set(re.findall(r'\b(?:flag|list)\(\s*"([^"]+)"', source))


def load_module(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    assert spec and spec.loader
    spec.loader.exec_module(module)
    return module


def check_python_modules(manifest: dict) -> list[str]:
    failures = []
    patches_dir = str(PATCHES)
    if patches_dir not in sys.path:
        sys.path.insert(0, patches_dir)
    try:
        target = load_module("sleepy_target_check", PATCHES / "target.py")
        target_data = target.load()
        if target_data != manifest["target"]:
            failures.append("target.py and manifest.json target differ")
        blocklist = load_module("sleepy_blocklist_check", PATCHES / "blocklist.py")
        hosts = set(blocklist.HOST_BLOCKLIST)
        for host in ("api.spotify.com", "dealer.spotify.com", "appsflyer.com", "firebaselogging"):
            if host not in hosts:
                failures.append(f"blocklist HOST_BLOCKLIST missing {host}")
        for host in ("firebaseinstallations.googleapis.com", "firebaseremoteconfig.googleapis.com"):
            if host in hosts:
                failures.append(f"blocklist HOST_BLOCKLIST blocks push host {host}")
        paths = set(blocklist.API_BLOCKLIST)
        for path in ("/quest", "/shop", "/wishlist", "/orbs", "/premium", "/nitro", "/typing", "/connections/spotify"):
            if path not in paths:
                failures.append(f"blocklist API_BLOCKLIST missing {path}")
    finally:
        if patches_dir in sys.path:
            sys.path.remove(patches_dir)
    return failures


def main(argv: list[str]) -> int:
    vdir = Path(argv[1]).resolve() if len(argv) > 1 else DISCORD / "build" / "android"
    manifest = json.loads(read_text(PATCHES / "manifest.json"))
    patch_ids = [p["id"] for p in manifest["patches"]]
    failures: list[str] = []

    # Coverage shape checks catch a new manifest patch or plugin flag without tests.
    for patch_id in patch_ids:
        if patch_id not in PATCH_CHECKS:
            failures.append(f"manifest patch {patch_id} has no harness checks")
    for patch_id in PATCH_CHECKS:
        if patch_id not in patch_ids:
            failures.append(f"harness check for unknown manifest patch {patch_id}")
    options = [p["option"] for p in manifest["patches"] if p.get("option")]
    for option in options:
        if option not in OPTION_COVERAGE:
            failures.append(f"manifest option {option} has no harness checks")
    for option in OPTION_COVERAGE:
        if option not in options:
            failures.append(f"harness check for unknown manifest option {option}")

    logs = {}
    log_lines = {}
    for key, filename in LOG_FILES.items():
        path = vdir / filename
        if not path.is_file():
            failures.append(f"missing patch log {path}")
            logs[key] = ""
            log_lines[key] = []
            continue
        text = read_text(path)
        logs[key] = text
        lines = text.splitlines()
        log_lines[key] = [
            line
            for line in lines
            if not re.search(r"\[FAIL\]", line)
            and re.search(r"\[(?:OK|SKIP|KEEP|WARN|off|settings)\]", line)
        ]
        for line in lines:
            if "[FAIL]" in line:
                failures.append(f"{filename}: {line.strip()}")

    # Script checks: run every producer even if another producer failed.
    script_results = {}
    for key, patterns in SCRIPT_CHECKS.items():
        bad = [p for p in patterns if not re.search(p, logs[key], re.M)]
        script_results[key] = not bad
        for pattern in bad:
            failures.append(f"script {key} log missing /{pattern}/")

    # Manifest patch checks.
    patch_results = {}
    rust_names = rust_tests()
    python_failures = check_python_modules(manifest)
    if python_failures:
        failures.extend(python_failures)
    python_ok = not python_failures
    for patch_id in patch_ids:
        ok = True
        checks = PATCH_CHECKS.get(patch_id, [])
        if not checks:
            ok = False
        for source, pattern in checks:
            if source == "python":
                passed = python_ok
            elif source == "rust":
                passed = pattern in rust_names
            else:
                passed = any(re.search(pattern, line) for line in log_lines.get(source, []))
            if not passed:
                ok = False
                failures.append(f"patch {patch_id}: {source} check failed /{pattern}/")
        patch_results[patch_id] = ok

    # Native plugin flag coverage.
    quiet_lib = read_text(QUIET_SRC / "lib.rs")
    quiet_gateway = read_text(QUIET_SRC / "gateway.rs")
    flags = config_keys(quiet_lib) | config_keys(quiet_gateway)
    for flag in sorted(flags):
        if flag not in PLUGIN_FLAG_TESTS:
            failures.append(f"quiet.json flag {flag} has no native test mapping")
    for flag, tests in PLUGIN_FLAG_TESTS.items():
        if flag not in flags:
            failures.append(f"stale native test mapping for unknown quiet.json flag {flag}")
        for name in tests:
            if name not in rust_names:
                failures.append(f"quiet.json flag {flag}: missing native test {name}")
    feature_results = {}
    for feature, tests in PLUGIN_FEATURE_TESTS.items():
        ok = True
        for name in tests:
            if name not in rust_names:
                ok = False
                failures.append(f"plugin {feature}: missing native test {name}")
        feature_results[feature] = ok

    # Print a complete per-item report; do not stop at the first failure.
    for patch_id in patch_ids:
        state = "PASS" if patch_results.get(patch_id) else "FAIL"
        print(f"[{state}] patch {patch_id}")
    for key in LOG_FILES:
        state = "PASS" if script_results.get(key) else "FAIL"
        print(f"[{state}] script {key}")
    for flag in sorted(flags):
        tests = PLUGIN_FLAG_TESTS.get(flag, [])
        ok = bool(tests) and all(t in rust_names for t in tests)
        print(f"[{'PASS' if ok else 'FAIL'}] plugin flag {flag}")
    for feature, ok in feature_results.items():
        print(f"[{'PASS' if ok else 'FAIL'}] plugin feature {feature}")
    for failure in failures:
        print(f"[FAIL] {failure}")
    if failures:
        print(f"[test_patch_suite] FAILED ({len(failures)} failure(s))")
        return 1
    print(f"[test_patch_suite] passed: {len(patch_ids)} patches, {len(LOG_FILES)} scripts, {len(flags)} flags, {len(feature_results)} features")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))

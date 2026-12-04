#!/usr/bin/env python3
"""Rebuild `DeviceResourceUsageRecorder$Companion.requestStatsInterceptor`.

This single interceptor is shared by every Discord OkHttp client that matters
here: the RN XHR client (JS traffic, which is where the Discord client actually
lives), the media download client, the bundle updater and Fresco. Requests whose
URL matches a tracking / monetisation entry are answered with a synthetic HTTP
204 instead of being sent.

The recorder's obfuscated interceptor is `ke/e` in 358.2 through 358.4.
Its argument is the Chain interface; the replacement casts it to the concrete
RealInterceptorChain before reading its request field. All four clients must
register it as an application interceptor before it can return a synthetic 204.

The 204 (rather than a dropped response) is deliberate: JS treats it as a
successful empty response and clears its retry buffer. Dropping the response
makes the client retry forever.

Usage: blocklist.py <decompiled-base-dir>
"""

import os
import re
import sys
import tempfile

SMALI_DIRS = ["smali", "smali_classes2", "smali_classes3", "smali_classes4"]

# Host patterns: matched anywhere in the request string.
# NOTE: api.spotify.com / dealer.spotify.com are blocked on purpose — breaking
# the Spotify integration (REST + listen-along WebSocket) is intended, not an
# oversight. An audit flagged it as a feature regression; the user confirmed the
# block is deliberate.
HOST_BLOCKLIST = [
    # Phoenix's external-reports endpoint (staff diagnostics / reporting).
    # The host library's own copy of this host is patched by phoenix.py; this
    # entry covers any Java/OkHttp request to the same endpoint.
    "phoenix-external-reports.vibeyard.tools",
    "api.spotify.com",
    "dealer.spotify.com",
    # video QoE analytics beacon (Mux/Litix) hit by the media player
    "img.litix.io",
    # Firebase Analytics. The SDK logs to firebaselogging-pa.googleapis.com,
    # which a literal "firebaselogging.googleapis.com" entry never matched —
    # match the prefix instead. Firebase Installations and the FCM/mtalk hosts
    # are deliberately absent: blocking them breaks push.
    "firebaselogging",
    "app-measurement.com",
    # Google Analytics (covers ssl./www./region1. subdomains)
    "google-analytics.com",
    "googletagmanager.com",
    "doubleclick.net",
    "googlesyndication.com",
    # Bare `sentry.io`, not `ingest.sentry.io`. Sentry moved to regional DSN
    # hosts (`o<org>.ingest.us.sentry.io`, `.de.`, `.eu.`), and the old rule
    # did not match any of them - it only matched the legacy single-region
    # form. The DSNs in this build are scrubbed so nothing can send today, but
    # a future version shipping a regional DSN would have sailed straight past
    # the old pattern. Bare `sentry.io` covers every DSN form and the docs.
    "sentry.io",
    # Sentry's replay bundle CDN
    "sentry-cdn.com",
    # AppsFlyer attribution. The SDK init is already no-op'd; this covers the
    # network side as well, including the OneLink short domain.
    "appsflyer.com",
    "appsflyersdk.com",
    "onelink.me",
    # Qualtrics surveys
    "qualtrics.com",
    # Datadog APM
    "datadog.discord.tools",
    # PayPal conversion beacon and the FraudNet script the checkout webview
    # loads. The SDK's own analytics logger is a full path under
    # www.paypal.com, not a separate host, so match that path narrowly rather
    # than blocking the payment site.
    "b.stats.paypal.com",
    "c.paypal.com",
    # Google Mobile Ads attribution beacon. Reachable only if the ads path
    # were live (it is stubbed), but the host string is still in the dex.
    "client-analytics.braintreegateway.com",
    "app.adjust.com",
    # Remaining SDK analytics hosts. Push/FCM hosts are deliberately not
    # listed; only their analytics siblings are.
    "firebasecrashlytics",
    "crashlytics.com",
    "bugsnag.com",
    "rollbar.com",
    "instabug.com",
    "embrace.io",
    "newrelic.com",
    "mixpanel.com",
    "hotjar.com",
    "fullstory.com",
    "smartlook.com",
    "heap.io",
    "braze.com",
    "iterable.com",
    "airship.com",
    "leanplum.com",
    "clevertap.com",
    "moengage.com",
    "singular.net",
    "kochava.com",
    "branch.io",
    "tenjin.io",
    "conviva.com",
    "mux.com",
    "amplitude.com",
    "segment.io",
    "quantserve.com",
    "scorecardresearch.com",
]

# Full queryless URL paths that live on otherwise-allowed hosts. These are not
# host rules: hostOf() cuts at the first "/", so a host entry with a path is dead.
PATH_BLOCKLIST = [
    # PayPal conversion/FraudNet beacon; the payment site itself stays allowed.
    "www.paypal.com/xoplatform/logger",
]

# API path patterns: matched only on Discord API URLs (those containing
# "/api/"). Without that gate a bare substring such as "/track" would also
# block a CDN attachment named "track1.mp3" or "shop.png".
API_BLOCKLIST = [
    # analytics / telemetry
    "/science",
    "/track",
    "scienc0",
    "/affinit",
    "/analytics_sessions",
    # client metrics upload — MonitoringAgent POSTs /metrics/v2 every 2 minutes
    "/metrics",
    # client_telemetry heartbeat (AnalyticsTrackingStore -> TelemetryEndpoints
    # .CLIENT_TELEMETRY). This one was live: it is a plain HTTP.post outside
    # the /science queue and was not blocked at all.
    "/beaker",
    # Discord-side Spotify content inventory (MY_SPOTIFY_CONTENT_INVENTORY) —
    # the one Spotify endpoint that is not on a Spotify host.
    "/content-inventory/users/@me/spotify",
    # The Spotify connection access token. `SpotifyActionCreators.getAccessToken`
    # GETs Discord's own /connections/spotify/<id>/access-token and uses it to
    # talk to the Spotify Web API. No host rule covers this - it is discord.com.
    # Without it the client has no credential even if it reaches api.spotify.com.
    "/connections/spotify",
    # usage statistics
    "/users/@me/activities/statistics",
    # app-rating and embedded surveys
    "/users/@me/survey",
    "/users/@me/embedded-survey",
    # ad attribution
    "/ads/",
    # debug endpoints
    "/debug/temporal",
    # storefront / promotions / quests
    "/storefront",
    "/quest",
    "/quest-home",
    "/promotion",
    "/bogo-promotions",
    "/shop",
    "/game-shop",
    "/collectibles",
    # `/collectibles` only matches a slash-prefixed segment. Two real endpoints
    # spell it as a hyphen compound, so the rule above misses both:
    #   /users/@me/claim-premium-collectibles-product
    #   /users/@me/valid-collectibles-gift-recipients-batch
    # Found by diffing every API-shaped path in the bundle against the rules.
    "-collectibles",
    "/wishlist",
    "/virtual_currency",
    "/perks",
    "/reward",
    # billing / monetisation
    "/users/@me/billing",
    "/billing",
    # 354.1 spellings that the older segment rules miss. `/purchase` covers
    # `/purchases`; `/store` covers `/store-layout` and `/store-terms`; the
    # remaining four are new checkout/perk surfaces in this bundle.
    "/purchase",
    "/store",
    "/authorize-payment",
    "/app-store-consent",
    "/reactivation-offers",
    "/activate-perk",
    # Play Store in-app purchases
    "/google-play/",
    # store listings and price tiers
    "/store/",
    "/entitlement",
    "/gift",
    "/subscription",
    "/guild-role-subscription",
    "/guild_role_subscriptions",
    "/guild_boosting",
    "/skus",
    "/purchases",
    "/checkout",
    "/payment",
    "/user-offer",
    "/referral",
    "/nitro",
    "/guilds/premium",
    "/boost",
    "/premium",
    # typing indicator — NoType
    "/typing",
    # Hyphenated compounds the entries above miss. Matching is a plain
    # `contains`, so "/reward" does not match "-reward-" and
    # "/guild-role-subscription" does not match "/role-subscriptions". These
    # are the live 346.2 spellings (Endpoints table in Constants.tsx).
    "/creator-monetization",
    "/role-subscriptions",
    "/virtual-currency",
    # Orbs Arcade enrollment/reset/claim endpoints. The feature is already
    # gated off by `useVirtualCurrencyMobileEnabled = {enabled:false}`, but the
    # three paths are new in 354.1 and only the claim path happens to match
    # `/reward`. Block the family rather than rely on the gate.
    "/orbs-arcade",
    "/outbound-promotions",
    "/partner-perks",
    "/program-rewards",
    "/tenure-reward",
    "/claim-reward",
    "/store-listing",
    "/application-storefront",
    "/applied-boosts",
    "/powerups",
    "/activities/statistics",
    # Native-only entries the sink already drops. The Java interceptor is the
    # layer that actually blocks a request, so these must be listed here too.
    "/analytics",
    "/telemetry",
    "/reporting",
    "/tracking",
    "/attribution",
    "/sentry",
    "/crash-report",
    "/external-reports",
    "/orbs",
    "/content-inventory",
    "/trial",
    "/upsell",
    "/iap",
]

DEFAULT_BASE = os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "..", "decompiled", "base"
)


# Obfuscated descriptors verified against each decoded tree before writing.
OKHTTP_358200 = {
    "response": "j90/n0",
    "response_ctor": (
        "(Lj90/h0;Lj90/g0;Ljava/lang/String;ILj90/v;Lj90/w;Lj90/p0;"
        "Lj90/n0;Lj90/n0;Lj90/n0;JJLn90/e;)V"
    ),
    "protocol": "j90/g0",
    "protocol_field": "i",          # HTTP_1_1
    "request": "j90/h0",
    "request_url_field": "a",
    "request_url_field_type": "Lj90/x;",
    "url": "j90/x",
    "headers": "j90/w",
    "chain": "o90/e",
    "chain_field": "w",             # Lj90/h0; (Request)
    "chain_proceed": "E0",          # E0(Request)Response
    "interceptor": "ke/e",
    "interceptor_method": "a",
    "interceptor_modifiers": "public final",
    "interceptor_desc": "(Lj90/y;)Lj90/n0;",
    # The interceptor method takes the Chain *interface*, so the body must
    # cast the argument before reading the RealInterceptorChain request field.
    "chain_cast": True,
    # The interceptor is an instance method, so p0 is `this` and the chain is
    # p1. Using p0 here is a VerifyError, not a silent miss.
    "chain_reg": "p1",
    "interfaces": ("j90/z", "j90/a0"),
    "registration_interface": "j90/z",
    "builder": "j90/e0",
    "registrations": ("rw/a", "hi/h", "q9/p", "cf/n"),
}

OKHTTP_358203 = {
    **OKHTTP_358200,
    "response": "k90/o0",
    "response_ctor": (
        "(Lk90/i0;Lk90/h0;Ljava/lang/String;ILk90/v;Lk90/x;Lk90/q0;"
        "Lk90/o0;Lk90/o0;Lk90/o0;JJLcom/discord/nativeapp/leyline/i4;)V"
    ),
    "protocol": "k90/h0",
    "request": "k90/i0",
    "request_url_field_type": "Lk90/y;",
    "url": "k90/y",
    "headers": "k90/x",
    "chain": "p90/e",
    "chain_proceed": "c",
    "interceptor_desc": "(Lk90/z;)Lk90/o0;",
    "interfaces": ("k90/z", "k90/a0"),
    "registration_interface": "k90/a0",
    "builder": "k90/f0",
    "registrations": ("gf/f", "q9/o", "r4/k", "cf/n"),
}


OKHTTP_358204 = {
    **OKHTTP_358203,
    "response": "k90/n0",
    "response_ctor": (
        "(Lk90/h0;Lk90/g0;Ljava/lang/String;ILk90/v;Lk90/w;Lk90/p0;"
        "Lk90/n0;Lk90/n0;Lk90/n0;JJLcom/discord/nativeapp/leyline/i4;)V"
    ),
    "protocol": "k90/g0",
    "protocol_field": "i",          # HTTP_1_1
    "request": "k90/h0",
    "request_url_field": "a",
    "request_url_field_type": "Lk90/x;",
    "url": "k90/x",
    "headers": "k90/w",
    "chain": "p90/e",
    "chain_proceed": "c",
    "interceptor_desc": "(Lk90/y;)Lk90/n0;",
    "interfaces": ("k90/z",),
    "registration_interface": "k90/z",
    "builder": "k90/e0",
    "registrations": ("kc/a2", "q9/o", "r4/k", "cf/n"),
}

PROFILES = {
    "358204": OKHTTP_358204,
    "358203": OKHTTP_358203,
    "358200": OKHTTP_358200,
}


def build_version(base):
    try:
        with open(os.path.join(base, "apktool.yml"), encoding="utf-8") as source:
            text = source.read()
    except OSError:
        return None
    match = re.search(r"^\s*versionCode:\s*['\"]?(\d+)", text, re.M)
    return match.group(1) if match else None


def smali_dirs(base):
    found = sorted(
        d for d in os.listdir(base)
        if d == "smali" or re.fullmatch(r"smali_classes\d+", d)
    )
    return found or SMALI_DIRS


def find_class(base, rel):
    for d in smali_dirs(base):
        p = os.path.join(base, d, rel)
        if os.path.exists(p):
            return p
    return None


def discover_okhttp(base):
    """Verify every obfuscated OkHttp type this version's interceptor needs.

    Returns the profile dict, or None if the build does not match it. The
    alternative to checking is writing a descriptor that assembles to a
    NoClassDefFoundError on every request, which is how 347.5 shipped once.
    """
    version = build_version(base)
    chosen = PROFILES.get(version)
    candidates = (
        [chosen]
        if chosen is not None
        else [
            p for p in (OKHTTP_358204, OKHTTP_358203, OKHTTP_358200)
            if find_class(base, p["response"] + ".smali") is not None
        ]
    )
    if len(candidates) != 1:
        return None
    profile = candidates[0]
    need = [
        profile["response"],
        profile["protocol"],
        profile["request"],
        profile["url"],
        profile["headers"],
        profile["chain"],
        profile["interceptor"],
        profile["builder"],
        *profile["interfaces"],
    ]
    for rel in need:
        if find_class(base, rel + ".smali") is None:
            print(f"    OkHttp profile does not match: {rel}.smali missing")
            return None
    def read(rel):
        with open(find_class(base, rel + ".smali"), encoding="utf-8") as source:
            return source.read()

    def field_desc(src, name):
        m = re.search(
            rf"^\.field[^\n]*\b{re.escape(name)}:([^\s]+)", src, re.M
        )
        return m.group(1) if m else None

    proto = read(profile["protocol"])
    if f'L{profile["protocol"]};->{profile["protocol_field"]}:' not in proto:
        print("    Protocol HTTP_1_1 field not found")
        return None
    resp = read(profile["response"])
    if f'<init>{profile["response_ctor"]}' not in resp:
        print("    Response constructor changed")
        return None
    req = read(profile["request"])
    got = field_desc(req, profile["request_url_field"])
    if got != profile["request_url_field_type"]:
        print(
            "    Request URL field type changed: "
            f"{profile['request_url_field']} is {got}, "
            f"expected {profile['request_url_field_type']}"
        )
        return None
    chain = read(profile["chain"])
    got = field_desc(chain, profile["chain_field"])
    if got != f"L{profile['request']};":
        print(
            "    Chain request field type changed: "
            f"{profile['chain_field']} is {got}"
        )
        return None
    proceed = (
        f"{profile['chain_proceed']}(L{profile['request']};)"
        f"L{profile['response']};"
    )
    if proceed not in chain:
        print("    Chain proceed method changed")
        return None
    headers = read(profile["headers"])
    if "<init>([Ljava/lang/String;)V" not in headers:
        print("    Headers constructor changed")
        return None
    interceptor = read(profile["interceptor"])
    if (
        f'.implements L{profile["registration_interface"]};' not in interceptor
        or profile["interceptor_desc"] not in interceptor
    ):
        print("    Interceptor signature changed")
        return None
    return profile


def application_registrations(base, profile):
    """Plan the register-scoped b -> a rewrite before writing the 204 body."""
    builder = re.escape(profile["builder"])
    interface = re.escape(profile["registration_interface"])
    interceptor = re.escape(profile["interceptor"])
    registration = re.compile(
        rf"^    new-instance ([vp]\d+), L{interceptor};\n"
        rf"(?:[ \t]*(?:\.line \d+|const/4 [^\n]+)?\n)*"
        rf"    invoke-direct \{{\1, [vp]\d+\}}, L{interceptor};-><init>\(I\)V\n"
        rf"(?:[ \t]*(?:\.line \d+)?\n)*"
        rf"    invoke-virtual \{{[vp]\d+, \1\}}, L{builder};->([ab])\(L{interface};\)V$",
        re.M,
    )
    edits = []
    for rel in profile["registrations"]:
        path = find_class(base, rel + ".smali")
        if path is None:
            raise ValueError(f"missing interceptor registration class {rel}")
        with open(path, encoding="utf-8") as source:
            text = source.read()
        matches = list(registration.finditer(text))
        if len(matches) != 1:
            raise ValueError(f"expected one stats interceptor registration in {rel}")
        at = matches[0].start(2)
        if text[at] == "b":
            edits.append((path, text[:at] + "a" + text[at + 1:]))
    return edits


def build_interceptor(profile):
    """The 354.1 blocklist body.

    Structure: read the request URL (never Request.toString(), which renders
    every header including X-Super-Properties), apply the host/API rules, then
    either call chain.proceed() or return a synthetic 204. The response is
    constructed directly on the obfuscated descriptor; its body and
    cache-control/prior-response slots are null, which OkHttp accepts.
    """
    p = profile
    modifiers = p.get("interceptor_modifiers", "public static")
    chain_reg = p.get("chain_reg", "p0")
    lines = [
        f".method {modifiers} {p['interceptor_method']}"
        f"{p['interceptor_desc']}",
        # Keep the original frame. `patch-function` rewrites the body only and
        # cannot grow the register file, so the 204 is built in a small helper
        # class rather than with 16 locals here.
        "    .locals 5",
        "",
        "    # Patch: blocklist - match the URL only.",
    ]
    if p.get("chain_cast"):
        lines += [f"    check-cast {chain_reg}, L{p['chain']};"]
    lines += [
        f"    iget-object v1, {chain_reg}, "
        f"L{p['chain']};->{p['chain_field']}:L{p['request']};",
        f"    iget-object v2, v1, L{p['request']};->{p['request_url_field']}:"
        f"{p['request_url_field_type']}",
        f"    check-cast v2, L{p['url']};",
        f"    invoke-virtual {{v2}}, L{p['url']};->toString()Ljava/lang/String;",
        "    move-result-object v2",
        "",
        "    # Host rules see the authority only and path rules the pathname, so",
        "    # a search term that names a host or a tracker is not dropped.",
        "    invoke-static {v2}, Lcom/discord/resource_usage/BlockedResponse;"
        "->withoutQuery(Ljava/lang/String;)Ljava/lang/String;",
        "    move-result-object v2",
        "    # v3 = the authority only, so a path or search term that names a",
        "    # blocked host is not mistaken for that host.",
        "    invoke-static {v2}, Lcom/discord/resource_usage/BlockedResponse;"
        "->hostOf(Ljava/lang/String;)Ljava/lang/String;",
        "    move-result-object v3",
        "    invoke-static {v2}, Lcom/discord/resource_usage/BlockedResponse;"
        "->pathOf(Ljava/lang/String;)Ljava/lang/String;",
        "    move-result-object v0",
        "",
    ]
    # Host rules run before v3 is reused for the API-URL flag.
    for entry in HOST_BLOCKLIST:
        lines += [
            f'    const-string v4, "{entry}"',
            "    invoke-virtual {v3, v4}, Ljava/lang/String;->contains(Ljava/lang/CharSequence;)Z",
            "    move-result v4",
            "    if-nez v4, :block",
            "",
        ]
    # Full-path rules use the queryless URL, not the authority.
    for entry in PATH_BLOCKLIST:
        lines += [
            f'    const-string v4, "{entry}"',
            "    invoke-virtual {v2, v4}, Ljava/lang/String;->contains(Ljava/lang/CharSequence;)Z",
            "    move-result v4",
            "    if-nez v4, :block",
            "",
        ]
    lines += [
        "    # v3 = is this a Discord API URL?",
        '    const-string v4, "/api/"',
        "    invoke-virtual {v0, v4}, Ljava/lang/String;->contains(Ljava/lang/CharSequence;)Z",
        "    move-result v3",
        '# A media-proxy URL embeds the origin after /external/<hmac>/, so it is',
        '# never treated as an API call.',
        '    const-string v4, "/external/"',
        "    invoke-virtual {v0, v4}, Ljava/lang/String;->contains(Ljava/lang/CharSequence;)Z",
        "    move-result v4",
        "    if-eqz v4, :not_proxied",
        "    const/4 v3, 0x0",
        "    :not_proxied",
        "",
    ]
    for i, entry in enumerate(API_BLOCKLIST):
        lines += [
            f'    const-string v4, "{entry}"',
            "    invoke-virtual {v0, v4}, Ljava/lang/String;->contains(Ljava/lang/CharSequence;)Z",
            "    move-result v4",
            f"    if-eqz v4, :skip_{i}",
            "    if-nez v3, :block",
            f"    :skip_{i}",
            "",
        ]
    lines += [
        "    # Not blocked - proceed.",
        f"    invoke-virtual {{{chain_reg}, v1}}, "
        f"L{p['chain']};->{p['chain_proceed']}"
        f"(L{p['request']};)L{p['response']};",
        "    move-result-object v0",
        "    return-object v0",
        "",
        "    :block",
        "    # Synthetic HTTP 204 No Content, built in a helper that owns the",
        "    # 16-register frame the Response constructor needs.",
        "    invoke-static {v1}, Lcom/discord/resource_usage/BlockedResponse;"
        f"->create(L{p['request']};)L{p['response']};",
        "    move-result-object v0",
        "    return-object v0",
        ".end method",
    ]
    return "\n".join(lines)


def build_helper(profile):
    """A tiny smali class that builds the synthetic 204.

    The interceptor's original frame has only five locals, and
    `patch-function` cannot grow it. Building `okhttp3.Response` needs a
    contiguous 16-register range, so that construction lives here instead.
    """
    p = profile
    return f""".class public final Lcom/discord/resource_usage/BlockedResponse;
.super Ljava/lang/Object;
.source "BlockedResponse.smali"

.method public static create(L{p['request']};)L{p['response']};
    .locals 17

    # The Response constructor's 15 argument words start at v2 so both `long`
    # parameters land on an even register pair (v12 and v14). v0 is scratch.
    new-instance v1, L{p['response']};
    move-object/from16 v2, p0
    sget-object v3, L{p['protocol']};->{p['protocol_field']}:L{p['protocol']};
    const-string v4, "No Content"
    const/16 v5, 0xcc
    const/4 v6, 0x0
    const/4 v0, 0x0
    new-array v0, v0, [Ljava/lang/String;
    new-instance v7, L{p['headers']};
    invoke-direct {{v7, v0}}, L{p['headers']};-><init>([Ljava/lang/String;)V
    const/4 v8, 0x0
    const/4 v9, 0x0
    const/4 v10, 0x0
    const/4 v11, 0x0
    const-wide/16 v12, 0x0
    const-wide/16 v14, 0x0
    const/16 v16, 0x0
    invoke-direct/range {{v1 .. v16}}, L{p['response']};-><init>{p['response_ctor']}
    return-object v1
.end method

.method public static withoutQuery(Ljava/lang/String;)Ljava/lang/String;
    .locals 2

    # Drop the query string: host rules must not match search text.
    const/16 v0, 0x3f
    invoke-virtual {{p0, v0}}, Ljava/lang/String;->indexOf(I)I
    move-result v0
    if-ltz v0, :done
    const/4 v1, 0x0
    invoke-virtual {{p0, v1, v0}}, Ljava/lang/String;->substring(II)Ljava/lang/String;
    move-result-object p0
    :done
    return-object p0
.end method

.method public static pathOf(Ljava/lang/String;)Ljava/lang/String;
    .locals 3

    # The pathname starts at the first slash after the scheme.
    const-string v0, "://"
    invoke-virtual {{p0, v0}}, Ljava/lang/String;->indexOf(Ljava/lang/String;)I
    move-result v0
    if-ltz v0, :noscheme
    add-int/lit8 v0, v0, 0x3
    goto :search
    :noscheme
    const/4 v0, 0x0
    :search
    const/16 v1, 0x2f
    invoke-virtual {{p0, v1, v0}}, Ljava/lang/String;->indexOf(II)I
    move-result v0
    if-ltz v0, :root
    invoke-virtual {{p0, v0}}, Ljava/lang/String;->substring(I)Ljava/lang/String;
    move-result-object v0
    return-object v0
    :root
    const-string v0, "/"
    return-object v0
.end method

.method public static hostOf(Ljava/lang/String;)Ljava/lang/String;
    .locals 3

    # The authority starts after the scheme and ends at the first slash,
    # query or fragment. A string with no scheme has no authority.
    const-string v0, "://"
    invoke-virtual {{p0, v0}}, Ljava/lang/String;->indexOf(Ljava/lang/String;)I
    move-result v0
    if-ltz v0, :none
    add-int/lit8 v0, v0, 0x3
    const/16 v1, 0x2f
    invoke-virtual {{p0, v1, v0}}, Ljava/lang/String;->indexOf(II)I
    move-result v1
    if-ltz v1, :no_slash
    invoke-virtual {{p0, v0, v1}}, Ljava/lang/String;->substring(II)Ljava/lang/String;
    move-result-object v0
    return-object v0
    :no_slash
    invoke-virtual {{p0, v0}}, Ljava/lang/String;->substring(I)Ljava/lang/String;
    move-result-object v0
    return-object v0
    :none
    const-string v0, ""
    return-object v0
.end method
"""


def _write_atomic(path, text):
    # mkstemp creates a fresh file, so a planted `.tmp` symlink cannot
    # redirect the write.
    fd, tmp = tempfile.mkstemp(
        prefix=os.path.basename(path) + ".", dir=os.path.dirname(path)
    )
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(text)
        os.replace(tmp, path)
    except BaseException:
        try:
            os.unlink(tmp)
        except FileNotFoundError:
            pass
        raise


def _missing(what):
    """The blocklist is a core privacy patch: absence is a build failure.

    Set BLOCKLIST_ALLOW_SKIP=1 only for a deliberate partial run.
    """
    if os.environ.get("BLOCKLIST_ALLOW_SKIP") == "1":
        print(f"  [SKIP] {what} (BLOCKLIST_ALLOW_SKIP=1)")
        return 0
    print(f"  [FAIL] {what} - the network blocklist would not be applied")
    return 1


def main():
    base = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else DEFAULT_BASE)
    print("=== BLOCKLIST INTERCEPTOR ===")

    profile = discover_okhttp(base)
    if profile is None:
        return _missing("OkHttp profile does not match this build")
    path = find_class(base, profile["interceptor"] + ".smali")
    if path is None:
        return _missing("interceptor class missing")

    try:
        registrations = application_registrations(base, profile)
    except ValueError as exc:
        return _missing(str(exc))

    modifiers = profile.get("interceptor_modifiers", "public static")
    marker = (
        f".method {modifiers} {profile['interceptor_method']}"
        f"{profile['interceptor_desc']}"
    )
    with open(path, encoding="utf-8") as f:
        s = f.read()
    expected = build_interceptor(profile)
    try:
        a = s.index(marker)
    except ValueError:
        print(
            "  [FAIL] stats interceptor method not found "
            f"({profile['interceptor']}.{profile['interceptor_method']})"
        )
        return 1
    e = s.index(".end method", a) + len(".end method")
    for registration_path, updated in registrations:
        _write_atomic(registration_path, updated)
    print(
        f'  [OK] all {len(profile["registrations"])} stats interceptors on the '
        f'application list ({len(registrations)} moved)'
    )
    # The helper owns the 16-register Response construction. Write it before
    # deciding whether the interceptor needs rebuilding, so an older tree with
    # the 16-local body still gets a working class.
    helper_dir = os.path.join(base, "smali", "com", "discord", "resource_usage")
    os.makedirs(helper_dir, exist_ok=True)
    _write_atomic(os.path.join(helper_dir, "BlockedResponse.smali"),
                  build_helper(profile))

    if s[a:e] == expected:
        print("  [SKIP] blocklist interceptor already rebuilt")
        return 0
    _write_atomic(path, s[:a] + expected + s[e:])
    print(
        f"  [OK] interceptor rebuilt ({len(HOST_BLOCKLIST)} host + "
        f"{len(PATH_BLOCKLIST)} path + {len(API_BLOCKLIST)} API entries)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())

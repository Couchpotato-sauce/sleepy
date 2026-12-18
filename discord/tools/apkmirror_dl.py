#!/usr/bin/env python3
"""Download an APKMirror release through a real Chromium (Playwright).

APKMirror sits behind a Cloudflare managed challenge that plain HTTP clients
(and headless Chrome with --dump-dom) cannot pass. Driving a real Chromium via
Playwright solves the challenge, after which the download URL can be fetched
with the browser context's own cookie jar.

Usage:
    apkmirror_dl.py <apkmirror-download-page-url> <outdir> [--allow-unverified]

Environment:
    HELIUM_BIN       path to a Chromium binary (default:
                     /opt/helium-browser-bin/chrome)
    APKMIRROR_SHA256 expected SHA-256 of the downloaded file; required unless
                     --allow-unverified is passed
"""

import hashlib
import html
import os
import re
import sys
import tempfile
from urllib.parse import urlparse

from playwright.sync_api import sync_playwright

CHROME = os.environ.get("HELIUM_BIN", "/opt/helium-browser-bin/chrome")
UA = (
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/152.0.0.0 Safari/537.36"
)


def allowed_url(url: str) -> bool:
    try:
        parsed = urlparse(url)
    except ValueError:
        return False
    host = (parsed.hostname or "").lower().rstrip(".")
    return (
        parsed.scheme == "https"
        and (host == "apkmirror.com" or host.endswith(".apkmirror.com"))
    )


def main() -> int:
    args = [arg for arg in sys.argv[1:] if arg != "--allow-unverified"]
    allow_unverified = "--allow-unverified" in sys.argv[1:]
    if len(args) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    url, outdir = args
    if not allowed_url(url):
        print("[fetch] URL must be an https apkmirror.com page", file=sys.stderr)
        return 2
    expected = os.environ.get("APKMIRROR_SHA256", "").strip().lower()
    if not expected and not allow_unverified:
        print("[fetch] set APKMIRROR_SHA256 or pass --allow-unverified", file=sys.stderr)
        return 2
    os.makedirs(outdir, exist_ok=True)

    with sync_playwright() as p:
        browser_args = ["--disable-blink-features=AutomationControlled"]
        if os.environ.get("APKMIRROR_NO_SANDBOX") == "1":
            browser_args.insert(0, "--no-sandbox")
        browser = p.chromium.launch(
            executable_path=CHROME,
            headless=True,
            args=browser_args,
        )
        ctx = browser.new_context(user_agent=UA, accept_downloads=True)
        page = ctx.new_page()
        print(f"[fetch] opening {url}", flush=True)
        page.goto(url, wait_until="domcontentloaded", timeout=120_000)
        page.wait_for_selector("a.downloadButton", timeout=60_000)

        href = page.get_attribute("a.downloadButton", "href")
        href = html.unescape(href or "")
        dl_url = (
            "https://www.apkmirror.com" + href if href.startswith("/") else href
        )
        if not allowed_url(dl_url):
            print("[fetch] download URL left apkmirror.com", file=sys.stderr)
            return 1
        print(f"[fetch] download url: {dl_url}", flush=True)

        resp = ctx.request.get(dl_url, timeout=1_800_000)
        if resp.status != 200:
            print(
                f"[fetch] unexpected status body: {resp.text()[:400]}",
                file=sys.stderr,
            )
            return 1

        # The /download/?key= endpoint returns an interstitial HTML page whose
        # only real payload is a link to download.php, which streams the file.
        if resp.headers.get("content-type", "").startswith("text/html"):
            m = re.search(
                r"/wp-content/themes/APKMirror/download\.php\?[^\"'<> ]+",
                resp.text(),
            )
            if not m:
                print(
                    "[fetch] no download.php link in interstitial",
                    file=sys.stderr,
                )
                return 1
            dl_url = "https://www.apkmirror.com" + html.unescape(m.group(0))
            if not allowed_url(dl_url):
                print("[fetch] real file URL left apkmirror.com", file=sys.stderr)
                return 1
            print(f"[fetch] real file url: {dl_url}", flush=True)
            resp = ctx.request.get(dl_url, timeout=1_800_000)
            if resp.status != 200:
                print(f"[fetch] file status {resp.status}", file=sys.stderr)
                return 1

        if not allowed_url(resp.url):
            print("[fetch] response URL left apkmirror.com", file=sys.stderr)
            return 1
        print(
            f"[fetch] status={resp.status} "
            f"content-length={resp.headers.get('content-length')}",
            flush=True,
        )
        body = resp.body()
        if len(body) > (1 << 30):
            print("[fetch] download exceeds the 1 GiB cap", file=sys.stderr)
            return 1
        digest = hashlib.sha256(body).hexdigest()
        print(f"[fetch] SHA-256 {digest}", flush=True)
        if expected and digest != expected:
            print("[fetch] SHA-256 mismatch", file=sys.stderr)
            return 1
        cd = resp.headers.get("content-disposition", "")
        m = re.search(r'filename="?([^";]+)"?', cd)
        name = (
            m.group(1)
            if m
            else os.path.basename(dl_url.split("?")[0]) or "download.bin"
        )
        # A server-controlled Content-Disposition must not escape outdir.
        name = os.path.basename(name.replace("\\", "/")).strip()
        if not name or name in {".", ".."}:
            name = "download.bin"
        out = os.path.join(outdir, name)
        root = os.path.realpath(outdir)
        if os.path.commonpath([root, os.path.realpath(out)]) != root:
            print(f"[fetch] refusing unsafe filename {name!r}", file=sys.stderr)
            return 1
        fd, tmp = tempfile.mkstemp(prefix=".apkmirror-", dir=root)
        try:
            os.fchmod(fd, 0o600)
            with os.fdopen(fd, "wb") as f:
                fd = -1
                f.write(body)
                f.flush()
                os.fsync(f.fileno())
            os.replace(tmp, out)
        except BaseException:
            if fd >= 0:
                os.close(fd)
            try:
                os.unlink(tmp)
            except OSError:
                pass
            raise
        print(f"[fetch] SAVED {out} ({os.path.getsize(out)} bytes)", flush=True)
        browser.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())

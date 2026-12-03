#!/usr/bin/env python3
"""DESIGN EXPLORATION ONLY: screenshots of every UI variant of the demo site.

Starts `adrmap preview` on the demo project (demo/) once per variant (ADRMAP_UI_VARIANT) and
writes five PNGs per variant to docs/design/ui-variants/<variant>/.

    cargo build --release
    pip install playwright && python -m playwright install chromium
    python3 scripts/ui-variants/screenshots.py [variant ...]    # default: current a b c d
"""
import os
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
BIN = ROOT / "target" / "release" / "adrmap"
DEMO = ROOT / "demo"
OUT = ROOT / "docs" / "design" / "ui-variants"
VARIANTS = {"current": "", "a": "a", "b": "b", "c": "c", "d": "d"}
NAMES = {"current": "current", "a": "a-docs", "b": "b-timeline", "c": "c-dashboard", "d": "d-editorial"}
ADR = "adr/20260924-split-payments-into-event-driven-services/"
DESKTOP = {"width": 1440, "height": 900}
MOBILE = {"width": 390, "height": 844}


def wait_up(url):
    for _ in range(100):
        try:
            urllib.request.urlopen(url, timeout=1)
            return
        except OSError:
            time.sleep(0.1)
    raise SystemExit(f"preview did not start at {url}")


def settle(page):
    page.wait_for_load_state("load")
    # Mermaid renders asynchronously.
    if page.locator("pre.mermaid").count():
        page.wait_for_selector(".mermaid-diagram svg", timeout=15000)
    page.wait_for_timeout(300)


def shoot(browser, base, out):
    out.mkdir(parents=True, exist_ok=True)

    def page_for(viewport, scheme="light", mobile=False):
        ctx = browser.new_context(
            viewport=viewport, color_scheme=scheme, device_scale_factor=1,
            is_mobile=mobile, has_touch=mobile,
        )
        return ctx.new_page()

    page = page_for(DESKTOP)
    page.goto(base)
    settle(page)
    page.screenshot(path=out / "1-home-desktop-light.png")

    page.goto(base + ADR)
    settle(page)
    page.screenshot(path=out / "2-adr-desktop-light.png")
    page.context.close()

    page = page_for(DESKTOP, "dark")
    page.goto(base + ADR)
    settle(page)
    page.screenshot(path=out / "3-adr-desktop-dark.png")
    page.context.close()

    # Search + an active filter (tag=architecture from the URL, then a typed query).
    page = page_for(DESKTOP)
    page.goto(base + ADR + "?tag=architecture")
    settle(page)
    page.locator(".filter-panel > summary").click()
    page.fill("#search", "payment")
    page.wait_for_timeout(400)
    page.screenshot(path=out / "4-search-filter-desktop.png")
    page.context.close()

    page = page_for(MOBILE, mobile=True)
    page.goto(base + ADR)
    settle(page)
    page.locator(".nav-toggle").click()
    page.wait_for_timeout(300)
    page.screenshot(path=out / "5-mobile-sidebar-open.png")
    page.context.close()


def main():
    chosen = sys.argv[1:] or list(VARIANTS)
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        for i, key in enumerate(chosen):
            port = 4710 + i
            env = dict(os.environ, ADRMAP_UI_VARIANT=VARIANTS[key])
            server = subprocess.Popen(
                [str(BIN), "preview", "--port", str(port)], cwd=DEMO, env=env,
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            )
            try:
                base = f"http://localhost:{port}/"
                wait_up(base)
                shoot(browser, base, OUT / NAMES[key])
                print("ok", key)
            finally:
                server.terminate()
                server.wait()
        browser.close()


if __name__ == "__main__":
    main()

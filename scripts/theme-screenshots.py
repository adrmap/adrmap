#!/usr/bin/env python3
"""Screenshots of every `[theme] style` of the site, from the demo project (demo/).

For each style, copies demo/ to a temporary directory with that style in its adrmap.toml, runs
`adrmap preview` on it and writes five PNGs to docs/themes/<style>/ (the gallery of the README and docs/website.md).

    cargo build --release
    pip install playwright && python -m playwright install chromium
    python3 scripts/theme-screenshots.py [style ...]    # default: every style
"""
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "target" / "release" / "adrmap"
DEMO = ROOT / "demo"
OUT = ROOT / "docs" / "themes"
STYLES = ["default", "docs", "timeline", "dashboard", "editorial"]
# A package ADR with a Mermaid sequence diagram near the top and Rust code below it.
ADR = "adr/payments/20260420-orchestrate-payment-capture-with-a-saga/"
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


def demo_with_style(style, tmp):
    """A copy of demo/ in `tmp` whose adrmap.toml sets `[theme] style`."""
    project = Path(tmp) / "demo"
    shutil.copytree(DEMO, project)
    config = project / "adrmap.toml"
    text = config.read_text()
    assert "[theme]\n" in text, "demo/adrmap.toml needs a [theme] table"
    config.write_text(text.replace("[theme]\n", f'[theme]\nstyle = "{style}"\n', 1))
    return project


def main():
    chosen = sys.argv[1:] or STYLES
    unknown = [s for s in chosen if s not in STYLES]
    if unknown:
        raise SystemExit(f"unknown style: {', '.join(unknown)} (expected: {', '.join(STYLES)})")
    with sync_playwright() as pw, tempfile.TemporaryDirectory() as tmp:
        browser = pw.chromium.launch()
        for i, style in enumerate(chosen):
            port = 4710 + i
            project = demo_with_style(style, Path(tmp) / style)
            server = subprocess.Popen(
                [str(BIN), "preview", "--port", str(port)], cwd=project,
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            )
            try:
                base = f"http://localhost:{port}/"
                wait_up(base)
                shoot(browser, base, OUT / style)
                print("ok", style)
            finally:
                server.terminate()
                server.wait()
        browser.close()


if __name__ == "__main__":
    main()

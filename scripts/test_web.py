#!/usr/bin/env python3
"""Verify the built site in a new Chrome profile, then restart Chrome offline."""

from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread

from PIL import Image, ImageChops
from playwright.sync_api import sync_playwright

DIST = Path(__file__).resolve().parents[1] / "dist"


def check_frame(page, theme, name):
    # Check the final pixels too: the layout can be correct even if the GPU
    # silently drops the image when taking over from the CPU renderer.
    page.locator("canvas:visible").first.wait_for()
    page.locator("[data-rune-static]").wait_for(state="hidden")
    page.evaluate("() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))")
    data = page.screenshot(path=DIST / "screenshots" / f"{name}.png")
    frame = Image.open(BytesIO(data)).convert("RGB")
    color = 8 if theme == "dark" else 250
    background = Image.new("RGB", frame.size, (color,) * 3)
    diff = ImageChops.difference(frame, background).convert("L")
    bounds = diff.point(lambda v: 255 if v > 24 else 0).getbbox()
    assert bounds, "blank frame"
    x, y, right, bottom = bounds
    assert abs(x + right - frame.width) < 20, bounds
    assert abs(y + bottom - frame.height) < 20, bounds
    assert 670 < right - x < 700 and 170 < bottom - y < 195, bounds


def launch(chrome, profile, url, offline):
    scheme = "dark" if offline else "light"
    browser = chrome.launch_persistent_context(
        profile, channel="chrome", headless=True, color_scheme=scheme,
        viewport={"width": 1050, "height": 650},
    )
    try:
        page = browser.pages[0]
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.on("requestfailed", lambda request: errors.append(request.url))
        page.add_init_script("document.addEventListener('runepresent', () => window.presented = true)")
        response = page.goto(url)
        assert response.ok and response.from_service_worker == offline
        page.wait_for_function("window.presented === true")
        page.wait_for_function("navigator.serviceWorker.controller?.state === 'activated'")
        check_frame(page, scheme, "offline" if offline else "light")
        if offline:
            bookmark = url + "?source=bookmark#splash"
            response = page.goto(bookmark)
            assert response.ok and response.from_service_worker and page.url == bookmark
            page.wait_for_function("window.presented === true")
            check_frame(page, scheme, "offline-bookmark")
        else:
            cached = page.evaluate("""async () => {
                const keys = await caches.keys();
                if (keys.length !== 1) throw Error("Unexpected cache count");
                const cache = await caches.open(keys[0]);
                return (await cache.keys()).map(request => request.url);
            }""")
            files = (path for path in (DIST / "web").rglob("*") if path.is_file())
            expected = {url + path.relative_to(DIST / "web").as_posix()
                        for path in files if path.name != "sw.js" and not path.name.startswith(".")}
            assert set(cached) == expected, set(cached) ^ expected
            cdp = browser.new_cdp_session(page)
            assert cdp.send("Page.getAppId")["appId"] == url
            assert not cdp.send("Page.getInstallabilityErrors")["installabilityErrors"]
            page.emulate_media(color_scheme="dark")
            check_frame(page, "dark", "dark")
        assert not errors, errors
    finally:
        browser.close()


def main():
    with TemporaryDirectory() as profile, sync_playwright() as pw:
        handler = partial(SimpleHTTPRequestHandler, directory=str(DIST))
        with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
            url = f"http://127.0.0.1:{server.server_port}/web/"
            Thread(target=server.serve_forever, daemon=True).start()
            try:
                launch(pw.chromium, profile, url, offline=False)
            finally:
                server.shutdown()
        launch(pw.chromium, profile, url, offline=True)


if __name__ == "__main__":
    main()

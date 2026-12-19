#!/usr/bin/env python3
"""Verify the built site in a new Chrome profile, then restart Chrome offline."""

from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread
from time import monotonic

from PIL import Image, ImageChops
from playwright.sync_api import expect, sync_playwright

DIST = Path(__file__).resolve().parents[1] / "dist"
FONTS = {"Inter-Regular.ttf", "Inter-Medium.ttf", "Inter-SemiBold.ttf"}


def capture(page, name, ready=None):
    page.locator("canvas:visible").first.wait_for()
    page.locator("[data-rune-static]").wait_for(state="hidden")
    # Rune can update the accessibility tree before a color transition ends.
    deadline = monotonic() + 5
    while True:
        page.evaluate("() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))")
        data = page.screenshot(path=DIST / "screenshots" / f"{name}.png")
        frame = Image.open(BytesIO(data)).convert("RGB")
        if ready is None or ready(frame):
            return frame
        assert monotonic() < deadline, f"{name}: frame did not settle"


def check_frame(page, theme, name):
    # Check the final pixels too: the layout can be correct even if the GPU
    # silently drops the image when taking over from the CPU renderer.
    color = 8 if theme == "dark" else 250
    frame = capture(page, name, lambda im: im.getpixel((6, 6)) == (color,) * 3)
    background = Image.new("RGB", frame.size, (color,) * 3)
    diff = ImageChops.difference(frame, background).convert("L")
    bounds = diff.point(lambda v: 255 if v > 24 else 0).getbbox()
    assert bounds, "blank frame"
    x, y, right, bottom = bounds
    assert abs(x + right - frame.width) < 20, bounds
    assert abs(y + bottom - frame.height) < 20, bounds
    assert 670 < right - x < 700 and 170 < bottom - y < 195, bounds


def control(page, name, role="button"):
    # The canvas also exposes a separate proxy for the current keyboard focus.
    return page.locator("[data-rune-a11y]").get_by_role(role, name=name, exact=True)


def click(page, name, role="button", *, button="left", touch=False):
    # Hit Rune's canvas at the accessible control's center, just like a real user.
    target = control(page, name, role)
    expect(target).to_be_in_viewport()
    box = target.bounding_box()
    x, y = box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
    if touch:
        page.touchscreen.tap(x, y)
    else:
        page.mouse.click(x, y, button=button)


def check_gallery(page, theme, name, compact=False):
    control(page, "Component gallery", "heading").wait_for()
    accent = "#57D5BC" if theme == "dark" else "#00766B"
    control(page, f"Accent {accent}, copy color").wait_for(state="attached")
    if compact:
        control(page, "Gallery sections").wait_for()
    else:
        control(page, "Gallery sections", "navigation").wait_for()
    expected = (20, 20, 20) if theme == "dark" else (255, 255, 255)
    frame = capture(page, name, lambda im: im.getpixel((im.width - 6, 6)) == expected)
    assert len(frame.getcolors(frame.width * frame.height)) > 250, name
    # The primary button is visible even on narrow screens. Match a patch of
    # the fill, tolerating the button's highlight and color-space rounding.
    box = control(page, "Add").bounding_box()
    patch = frame.crop((box["x"], box["y"], box["x"] + box["width"], box["y"] + box["height"]))
    diff = ImageChops.difference(patch, Image.new("RGB", patch.size, accent))
    assert sum(max(pixel) < 22 for pixel in diff.get_flattened_data()) > 300, name


def edit_name(page, *, touch=False):
    click(page, "Name", "textbox", touch=touch)
    # While editing, Rune exposes the actual text input outside the canvas tree.
    editor = page.locator('textarea[aria-label="Name"]')
    expect(editor).to_be_focused()
    if touch:
        expect(editor).to_have_attribute("autocapitalize", "none")
        expect(editor).to_have_attribute("autocorrect", "off")
    page.keyboard.insert_text(" тест")
    expect(editor).to_have_attribute("aria-invalid", "true")
    expect(editor).to_have_value("web-api тест")


def exercise_gallery(page):
    page.set_viewport_size({"width": 1280, "height": 800})
    page.mouse.click(640, 400)
    check_gallery(page, "dark", "gallery-dark")
    click(page, "Light", "radio")
    check_gallery(page, "light", "gallery-light")
    click(page, "Show grid", "switch")
    expect(control(page, "Show grid", "switch")).not_to_be_checked()
    edit_name(page)
    page.keyboard.press("Tab")
    page.keyboard.press("Enter")
    control(page, "Environment", "listbox").wait_for()
    click(page, "Staging", "option")
    expect(control(page, "Environment", "combobox")).to_contain_text("Staging")
    click(page, "Menu", button="right")
    click(page, "Show grid", "menuitemcheckbox")
    expect(control(page, "Show grid", "switch")).to_be_checked()
    click(page, "Menu")
    control(page, "Example actions", "menu").wait_for()
    page.keyboard.press("Escape")
    click(page, "Dialog")
    control(page, "Reset examples?", "dialog").wait_for()
    # A missing GPU layer shader used to paint a second logo over the scrim.
    capture(page, "gallery-dialog", lambda im: 175 <= max(im.getpixel((4, 42))) <= 181)
    page.keyboard.press("Escape")
    expect(control(page, "Name", "textbox")).to_have_attribute("aria-invalid", "true")
    click(page, "Reset")
    control(page, "Reset examples?", "dialog").wait_for()
    click(page, "Reset")
    control(page, "Examples reset", "status").wait_for()
    expect(control(page, "Environment", "combobox")).to_contain_text("Development")
    expect(control(page, "Light", "radio")).to_be_checked()
    click(page, "Colors")
    control(page, "Surfaces and borders", "heading").wait_for()
    swatch = control(page, "Accent #00766B, copy color").bounding_box()
    pixel = (round(swatch["x"] + swatch["width"] / 2), round(swatch["y"] + 16))
    capture(page, "gallery-colors", lambda im: im.getpixel(pixel) == (0, 118, 107))
    click(page, "Launch screen")
    control(page, "Open component gallery").wait_for()


def offline_gallery(page, url):
    page.set_viewport_size({"width": 390, "height": 844})
    response = page.goto(url + "?gallery#offline")
    assert response.ok and response.from_service_worker
    page.wait_for_function("window.presented === true")
    check_gallery(page, "dark", "gallery-offline", compact=True)
    assert control(page, "Gallery sections").bounding_box()["height"] >= 44
    click(page, "Gallery sections", touch=True)
    click(page, "Fields", "menuitemradio", touch=True)
    control(page, "Fields", "heading").wait_for()
    edit_name(page, touch=True)
    capture(page, "gallery-offline-input")
    # This currency symbol is outside Rune's embedded Inter subset. Make the
    # offline test exercise the on-demand font loader as well as precaching.
    page.keyboard.insert_text(" ₾")
    page.wait_for_function("""performance.getEntriesByType("resource")
        .filter(e => e.name.endsWith(".ttf")).length === 3""")
    timings = page.evaluate("""performance.getEntriesByType("resource")
        .map(e => [e.name, e.transferSize, e.workerStart, e.responseStatus])""")
    # This is the third navigation. Chrome can reuse JS and images from
    # memory, but the first request for each full font must reach the worker.
    assert all(size == 0 and code == 200 for _, size, _, code in timings), timings
    fonts = {url.rsplit("/", 1)[-1] for url, _, worker, _ in timings
             if url.endswith(".ttf") and worker > 0}
    assert fonts == FONTS, timings


def launch(chrome, profile, url, offline):
    scheme = "dark" if offline else "light"
    browser = chrome.launch_persistent_context(
        profile, channel="chrome", headless=True, color_scheme=scheme, reduced_motion="reduce",
        viewport={"width": 1050, "height": 650}, has_touch=offline,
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
            offline_gallery(page, url)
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
            assert {u.rsplit("/", 1)[-1] for u in cached if u.endswith(".ttf")} == FONTS
            cdp = browser.new_cdp_session(page)
            assert cdp.send("Page.getAppId")["appId"] == url
            assert not cdp.send("Page.getInstallabilityErrors")["installabilityErrors"]
            page.emulate_media(color_scheme="dark")
            check_frame(page, "dark", "dark")
            exercise_gallery(page)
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

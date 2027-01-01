"""Check opt-in, offline launch, failed and successful upgrades on localhost.

Run with a freshly assembled demo image context. Requires Python 3.10+,
Playwright for Python and its Chromium browser. All profiles are temporary.
"""
from contextlib import contextmanager
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread
import sys

from playwright.sync_api import sync_playwright, expect


class Handler(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.server.paths.append(self.path)
        if self.server.broken and self.path.endswith("/calc.html"):
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.end_headers()
            self.wfile.write(b"partial release")
        elif self.server.version and self.path.endswith("/worker.js"):
            worker = (self.server.folder / "worker.js").read_text("utf8")
            # A different script version must not share the original cache.
            body = worker.replace('const RELEASE = "', 'const RELEASE = "upgrade-').encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/javascript")
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(body)
        else:
            super().do_GET()


@contextmanager
def serve(root):
    handler = partial(Handler, directory=str(root))
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        server.paths = []
        server.folder = root / "apps/calc/offline"
        server.broken = server.version = False
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()


def versions(page):
    return page.evaluate("async () => (await caches.keys()).filter(k => k.startsWith('hart-office-calc-'))")


def upgrade(page):
    return page.evaluate("""async () => {
      const reg = await navigator.serviceWorker.ready;
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(Error('Worker update timed out')), 30000);
        reg.addEventListener('updatefound', () => {
          const next = reg.installing;
          next.addEventListener('statechange', () => {
            if (['activated', 'redundant'].includes(next.state)) {
              clearTimeout(timer);
              resolve(next.state);
            }
          });
        }, { once:true });
        reg.update().catch(reject);
      });
    }""")


def check(context):
    root = context / "site"
    assert (root / "apps/calc/offline/worker.js").is_file()
    with sync_playwright() as pw, TemporaryDirectory() as profile:
        with serve(root) as server:
            url = f"http://127.0.0.1:{server.server_port}/apps/calc/offline/"
            browser = pw.chromium.launch_persistent_context(profile, headless=True)
            try:
                page = browser.pages[0]
                page.goto(url)
                status = page.locator("#status")
                expect(status).to_contain_text("is off")
                assert not versions(page)
                assert not any(p.endswith("calc.html") for p in server.paths)
                page.locator("#enable").click()
                expect(status).to_contain_text("Ready offline", timeout=30000)
                original = versions(page)
                assert len(original) == 1
                # A matching URL alone must not count as a working editor.
                for damage in ("replace", "remove"):
                    browser.set_offline(True)
                    page.evaluate("""async ([cacheName, damage]) => {
                        const cache = await caches.open(cacheName);
                        const path = new URL('calc.html', location.href);
                        if (damage === 'replace') await cache.put(path, new Response('partial'));
                        else await cache.delete(path);
                    }""", [original[0], damage])
                    page.locator("#verify").click()
                    expect(status).to_contain_text("missing or damaged")
                    expect(page.locator("#launch")).to_be_hidden()
                    browser.set_offline(False)
                    if damage == "replace":
                        server.broken = True
                        page.locator("#enable").click()
                        expect(status).to_contain_text("Could not restore", timeout=30000)
                        assert versions(page) == original
                        assert page.evaluate("""async name => !!(await caches.match(
                            new URL('setup.js', location.href), {cacheName:name}))""", original[0])
                        server.broken = False
                    page.locator("#enable").click()
                    expect(status).to_contain_text("Ready offline", timeout=30000)
                    assert versions(page) == original
                browser.set_offline(True)
                page.locator("#verify").click()
                expect(status).to_contain_text("All app files checked")
                browser.set_offline(False)
                editor = browser.new_page()
                editor.goto(url + "calc.html")
                expect(editor.locator("#msg")).to_contain_text("Ready.")
                editor.locator("#scroller").focus()
                editor.keyboard.type("123")
                editor.keyboard.press("Enter")
                expect(editor.locator("#editor")).to_be_hidden()
                server.version = server.broken = True
                assert upgrade(page) == "redundant"
                assert versions(page) == original
                server.broken = False
                assert upgrade(page) == "activated"
                updated = versions(page)
                assert len(updated) == 1 and updated != original
                editor.locator("#name").fill("A1")
                editor.locator("#name").press("Enter")
                expect(editor.locator("#formula")).to_have_value("123")
                browser.set_offline(True)
                assert page.reload().from_service_worker
                expect(status).to_contain_text("Ready offline")
            finally:
                browser.close()
        # Neither the fixture server nor the original browser process is running.
        browser = pw.chromium.launch_persistent_context(profile, offline=True, headless=True)
        try:
            editor = browser.pages[0]
            assert editor.goto(url + "calc.html").from_service_worker
            expect(editor.locator("#msg")).to_contain_text("Ready.")
            assert versions(editor) == updated
            editor.goto(url)
            editor.locator("#clear").click()
            expect(editor.locator("#status")).to_contain_text("files removed")
            assert not versions(editor)
        finally:
            browser.close()
    print("Offline launch and update checks passed.")


if __name__ == "__main__":
    check(Path(sys.argv[1]).resolve())

#!/usr/bin/env python3
"""Serve build/site on 127.0.0.1.

--test-rom also serves the ROM and the movies under /__test, for the browser check."""

import argparse
import contextlib
import sys
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "build" / "site"


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, options, *args, **kwargs):
        self.options = options
        super().__init__(*args, directory=SITE, **kwargs)

    def log_message(self, *_args):
        pass

    def translate_path(self, path):
        if self.options.test_rom and path == "/__test/rom":
            return str(ROOT / "rom" / "ristar.md")
        if self.options.test_rom and path.startswith("/__test/movie/"):
            return str(ROOT / "movies" / (Path(path).name + ".txt"))
        return super().translate_path(path)

    def end_headers(self):
        # Without these two a page gets no SharedArrayBuffer; web/isolate.js adds them on a host that cannot.
        if not self.options.plain_host:
            self.send_header("Cross-Origin-Opener-Policy", "same-origin")
            self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        self.send_header("Cache-Control", "no-store")
        super().end_headers()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=8123, help="0 picks a free one")
    parser.add_argument("--test-rom", action="store_true")
    parser.add_argument("--plain-host", action="store_true", help="send no isolation headers, like GitHub Pages")
    options = parser.parse_args()
    if not SITE.is_dir():
        sys.exit("run ./dev web-site first")
    server = ThreadingHTTPServer(("127.0.0.1", options.port), partial(Handler, options))
    print("http://127.0.0.1:%d" % server.server_port, flush=True)
    with contextlib.suppress(KeyboardInterrupt):
        server.serve_forever()


if __name__ == "__main__":
    main()

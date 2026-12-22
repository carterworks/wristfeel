#!/usr/bin/env python3
"""Serve the page from build/site with the headers SharedArrayBuffer needs.

The test-only routes exist so the browser check can hand the page the user's own
ROM and a movie without copying either into build/site. They are disabled unless
--test-rom is given, the server binds 127.0.0.1 only, and every request is
checked against that address as well.
"""

import argparse
import mimetypes
import os
import re
import sys
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import unquote, urlsplit

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BUNDLE = os.path.join(ROOT, "build", "site")
ROM = os.path.join(ROOT, "rom", "ristar.md")
MOVIES = os.path.join(ROOT, "movies")
MOVIE_NAME = re.compile(r"^[A-Za-z0-9_-]+$")

MIME = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".mjs": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".wasm": "application/wasm",
    ".png": "image/png",
    ".map": "application/json",
}


class Handler(BaseHTTPRequestHandler):
    server_version = "ristar-web-serve"
    test_rom = False
    isolation = True

    def log_message(self, fmt, *args):
        if os.environ.get("WEB_SERVE_QUIET"):
            return
        super().log_message(fmt, *args)

    def end_headers(self):
        if self.isolation:
            self.send_header("Cross-Origin-Opener-Policy", "same-origin")
            self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
            self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def do_GET(self):
        self.respond(send_body=True)

    def do_HEAD(self):
        self.respond(send_body=False)

    def respond(self, send_body):
        if self.client_address[0] not in ("127.0.0.1", "::1"):
            self.send_error(HTTPStatus.FORBIDDEN)
            return
        path = unquote(urlsplit(self.path).path)
        if path == "/":
            path = "/index.html"
        if path == "/__test/rom":
            self.serve_test_file(ROM, "application/octet-stream", send_body)
            return
        if path.startswith("/__test/movie/"):
            name = path[len("/__test/movie/"):]
            if not MOVIE_NAME.match(name):
                self.send_error(HTTPStatus.NOT_FOUND)
                return
            self.serve_test_file(os.path.join(MOVIES, name + ".txt"),
                                 "text/plain; charset=utf-8", send_body)
            return
        self.serve_bundle(path, send_body)

    def serve_test_file(self, path, content_type, send_body):
        if not self.test_rom:
            self.send_error(HTTPStatus.NOT_FOUND)
            return
        self.send_file(path, content_type, send_body)

    def serve_bundle(self, path, send_body):
        target = os.path.realpath(os.path.join(BUNDLE, path.lstrip("/")))
        if target != BUNDLE and not target.startswith(BUNDLE + os.sep):
            self.send_error(HTTPStatus.FORBIDDEN)
            return
        content_type = MIME.get(os.path.splitext(target)[1].lower())
        if content_type is None:
            content_type = mimetypes.guess_type(target)[0] or "application/octet-stream"
        self.send_file(target, content_type, send_body)

    def send_file(self, path, content_type, send_body):
        try:
            f = open(path, "rb")
        except OSError:
            self.send_error(HTTPStatus.NOT_FOUND)
            return
        with f:
            size = os.fstat(f.fileno()).st_size
            self.send_response(HTTPStatus.OK)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(size))
            self.end_headers()
            if send_body:
                try:
                    while True:
                        chunk = f.read(1 << 16)
                        if not chunk:
                            break
                        self.wfile.write(chunk)
                except (BrokenPipeError, ConnectionResetError):
                    pass


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=8123,
                        help="port to bind on 127.0.0.1 (0 picks a free one)")
    parser.add_argument("--test-rom", action="store_true",
                        help="enable /__test/rom and /__test/movie/<name>")
    parser.add_argument("--plain-host", action="store_true",
                        help="send no isolation headers, like GitHub Pages")
    args = parser.parse_args()

    if not os.path.isdir(BUNDLE):
        sys.exit("web-serve: missing %s; run ./dev web-build" % BUNDLE)
    Handler.test_rom = args.test_rom
    Handler.isolation = not args.plain_host
    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    print("PORT %d" % server.server_address[1], flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()

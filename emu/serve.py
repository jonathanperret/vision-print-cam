#!/usr/bin/env python3
"""Local server for the emulator page: emu/serve.py [--port 8642]

Serves emu/web/ on 127.0.0.1 only, with the right type for .wasm and no caching, and makes the page reload
itself when a served file changes: /__reload is a server-sent event stream that gives a fingerprint of the web/
tree (paths, sizes, modification times) at connection and again whenever it changes; the page reloads when the
fingerprint differs from the first one it saw (so it also reloads after this server is restarted over changed files).
Python standard library only. Stop it with Ctrl-C.
"""
import argparse
import hashlib
import os
import subprocess
import sys
import tempfile
import threading
import time
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

WEB = Path(__file__).resolve().parent / "web"
DOCS = WEB.parent.parent / "docs"
REFERENCE = Path(tempfile.mkdtemp(prefix="vpc-reference-")) / "hardware"   # made from DOCS
POLL_SECONDS = 0.3


def fingerprint(tree=None) -> str:
    """Changes when any file under `tree` (by default web/, and the reference's pages) is added, removed, resized or touched."""
    if tree is None:
        return fingerprint(WEB) + fingerprint(REFERENCE)
    h = hashlib.sha1()
    for folder, folders, names in os.walk(tree):
        folders.sort()
        for name in sorted(names):
            if name.startswith("."):
                continue
            path = os.path.join(folder, name)
            try:
                st = os.stat(path)
            except OSError:
                continue
            h.update(f"{os.path.relpath(path, tree)}\0{st.st_size}\0{st.st_mtime_ns}\n".encode())
    return h.hexdigest()[:16]


def make_reference():
    """Makes the hardware reference's pages, again each time a file of docs/ changes."""
    last = None
    while True:
        now = fingerprint(DOCS)
        if now != last:
            last = now
            done = subprocess.run([sys.executable, DOCS / "web/build.py", REFERENCE], capture_output=True, text=True)
            print("hardware reference: " + ((done.stdout or done.stderr).strip().splitlines() or ["?"])[-1], file=sys.stderr)
        time.sleep(POLL_SECONDS)


class Handler(SimpleHTTPRequestHandler):
    extensions_map = {**SimpleHTTPRequestHandler.extensions_map, ".wasm": "application/wasm", ".js": "text/javascript",
                      ".mjs": "text/javascript", ".json": "application/json", ".elf": "application/octet-stream",
                      ".bin": "application/octet-stream"}

    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(WEB), **kwargs)

    def translate_path(self, path):
        if path.split("?")[0].startswith("/hardware/"):
            return super().translate_path(path).replace(str(WEB), str(REFERENCE.parent), 1)
        return super().translate_path(path)

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def do_GET(self):
        if self.path.split("?")[0] == "/__reload":
            return self.reload_stream()
        return super().do_GET()

    def reload_stream(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Connection", "close")
        self.end_headers()
        last, quiet = None, 0.0
        try:
            while True:
                current = fingerprint()
                if current != last:
                    self.wfile.write(f"data: {current}\n\n".encode())
                    self.wfile.flush()
                    last, quiet = current, 0.0
                elif quiet >= 15:                     # a comment line now and then, to notice a closed tab
                    self.wfile.write(b": still here\n\n")
                    self.wfile.flush()
                    quiet = 0.0
                time.sleep(POLL_SECONDS)
                quiet += POLL_SECONDS
        except (BrokenPipeError, ConnectionResetError, OSError):
            pass

    def log_message(self, format, *args):
        if "/__reload" not in (args[0] if args and isinstance(args[0], str) else ""):
            super().log_message(format, *args)


class Server(ThreadingHTTPServer):
    daemon_threads = True          # open event streams do not keep the program alive after Ctrl-C
    allow_reuse_address = True


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--port", type=int, default=8642)
    args = parser.parse_args()
    for needed, hint in (("vpc.wasm", "./build-web.sh"), ("assets", "./copy-assets.sh")):
        if not (WEB / needed).exists():
            print(f"note: web/{needed} is missing: run {hint}", file=sys.stderr)
    threading.Thread(target=make_reference, daemon=True).start()
    server = Server(("127.0.0.1", args.port), Handler)
    print(f"serving {WEB} at http://127.0.0.1:{args.port}/  (reloads the page when a file changes; Ctrl-C to stop)", file=sys.stderr)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nstopped", file=sys.stderr)
    finally:
        server.server_close()


if __name__ == "__main__":
    main()

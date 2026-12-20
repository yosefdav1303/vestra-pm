#!/usr/bin/env python3
"""Serve the newest Vestra Windows installer without exposing release URLs."""

import os
import re
import shutil
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

RELEASE_PAGE = "https://github.com/yosefdav1303/vestra-pm/releases/latest"
RELEASE_DOWNLOAD = "https://github.com/yosefdav1303/vestra-pm/releases/download"
CACHE_DIR = Path(os.environ.get("CACHE_DIR", "/cache"))
CACHE_SECONDS = int(os.environ.get("CACHE_SECONDS", "60"))
PORT = int(os.environ.get("PORT", "8080"))
USER_AGENT = "vstra-download-proxy/1.0"

state = {"version": None, "checked": 0.0}
download_lock = threading.Lock()


def request(url, timeout=10, method="GET"):
    return urllib.request.Request(
        url,
        method=method,
        headers={"User-Agent": USER_AGENT},
    )


def resolve_latest_version():
    now = time.time()
    if state["version"] and now - state["checked"] < CACHE_SECONDS:
        return state["version"]
    try:
        with urllib.request.urlopen(
            request(RELEASE_PAGE, timeout=8, method="HEAD"), timeout=8
        ) as response:
            final_url = urllib.parse.urlsplit(response.geturl())
        tag = urllib.parse.unquote(final_url.path.rstrip("/").rsplit("/", 1)[-1])
        version = tag.removeprefix("v").removeprefix("V")
        if not re.fullmatch(r"\d+\.\d+\.\d+(?:[-+][A-Za-z0-9.-]+)?", version):
            raise ValueError(f"Unexpected release tag: {tag}")
    except (OSError, ValueError, urllib.error.URLError):
        if state["version"]:
            return state["version"]
        raise
    state["version"] = version
    state["checked"] = now
    return version


def installer_name(version):
    return f"Vestra_{version}_x64-setup.exe"


def ensure_installer(version):
    filename = installer_name(version)
    target = CACHE_DIR / filename
    if target.is_file() and target.stat().st_size > 0:
        return target
    with download_lock:
        if target.is_file() and target.stat().st_size > 0:
            return target
        CACHE_DIR.mkdir(parents=True, exist_ok=True)
        temporary = target.with_name(f".{filename}.part")
        url = f"{RELEASE_DOWNLOAD}/v{version}/{filename}"
        try:
            with urllib.request.urlopen(request(url, timeout=20), timeout=20) as response:
                expected_header = response.headers.get("Content-Length")
                expected_size = int(expected_header) if expected_header else None
                written = 0
                with temporary.open("wb") as output:
                    while chunk := response.read(256 * 1024):
                        output.write(chunk)
                        written += len(chunk)
            if written == 0:
                raise OSError("Downloaded installer is empty")
            if expected_size is not None and written != expected_size:
                raise OSError(
                    f"Downloaded installer is truncated: {written} of {expected_size} bytes"
                )
            os.replace(temporary, target)
        finally:
            temporary.unlink(missing_ok=True)
    return target


def refresh_cache():
    while True:
        try:
            ensure_installer(resolve_latest_version())
        except Exception:
            pass
        time.sleep(CACHE_SECONDS)


class DownloadHandler(BaseHTTPRequestHandler):
    server_version = "VestraDownload/1.0"

    def do_HEAD(self):
        self.handle_request(head_only=True)

    def do_GET(self):
        self.handle_request()

    def handle_request(self, head_only=False):
        path = urllib.parse.urlsplit(self.path).path.rstrip("/")
        if path == "/healthz":
            body = b"ok\n"
            self.send_response(200)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            if not head_only:
                self.wfile.write(body)
            return
        if path != "/download/windows":
            self.send_error(404)
            return
        try:
            version = resolve_latest_version()
            installer = ensure_installer(version)
        except Exception:
            self.send_error(502, "Installer temporarily unavailable")
            return

        size = installer.stat().st_size
        filename = installer.name
        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Length", str(size))
        self.send_header("Content-Disposition", f'attachment; filename="{filename}"')
        self.send_header("Cache-Control", "no-cache")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.end_headers()
        if head_only:
            return
        with installer.open("rb") as source:
            shutil.copyfileobj(source, self.wfile, 256 * 1024)


def main():
    CACHE_DIR.mkdir(parents=True, exist_ok=True)
    threading.Thread(target=refresh_cache, daemon=True).start()
    ThreadingHTTPServer(("0.0.0.0", PORT), DownloadHandler).serve_forever()


if __name__ == "__main__":
    main()

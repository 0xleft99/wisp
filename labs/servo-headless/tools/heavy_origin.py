"""Deterministic offline origin. All images and document bytes are synthetic."""
import hashlib
import struct
import threading
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def png(side, variant=0, textured=False):
    def chunk(kind, payload):
        return (struct.pack(">I", len(payload)) + kind + payload
                + struct.pack(">I", zlib.crc32(kind + payload)))
    info = struct.pack(">IIBBBBB", side, side, 8, 2, 0, 0, 0)
    if textured:
        # Sub-filter form of ((x + variant) % 256, y % 256, y // 256).
        # Every row is different and the entire source plane is required.
        tail = bytes([1, 0, 0]) * (side - 1)
        pixels = b"".join(bytes([1, variant, y % 256, y // 256]) + tail for y in range(side))
    else:
        pixels = (b"\0" + bytes([10 + variant, 70, 190]) * side) * side
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", info) + chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b"")


class Site(ThreadingHTTPServer):
    request_queue_size = 128
    daemon_threads = True

    def __init__(self):
        super().__init__(("127.0.0.1", 0), Resource)
        self.seen = []
        self.lock = threading.Lock()
        self.pixels = {k: png(k) for k in (64, 1024)}
        # Distinct compressed bodies AND full-size pixel planes, same DOM.
        self.distinct = [png(1024, i) for i in range(24)]
        self.textured = [png(1024, i, True) for i in range(24)]
        self.digests = set()
        self.cards = "".join(
            f"<article><h2>Part {i}</h2><p>Line <b>{i}</b> / content * _</p><button>Open {i}</button></article>"
            for i in range(2000)
        )

    def reset(self):
        with self.lock:
            self.seen.clear()
            self.digests.clear()

    def counts(self):
        with self.lock:
            return {k: self.seen.count(k) for k in set(self.seen)}


class Resource(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def do_GET(self):
        parts = self.path.split("?")[0].strip("/").split("/")
        kind = parts[0]
        if kind == "doc":
            _, case, key = parts
            assert case in ("small", "dom", "images", "heavy", "burst", "motion", "unique", "mixed", "pixels", "dense", "inspect")
            count = 0 if case == "small" else 24
            side = 64 if case == "dom" else 1024
            cards = "" if case in ("images", "small") else self.server.cards
            variants = 24 if case in ("unique", "pixels", "dense", "inspect") else 12 if case == "mixed" else 1
            prefix = "dense" if case in ("dense", "inspect") else "plain"
            images = "".join(
                f'<img width="48" height="48" src="/pixel/{side}/{key}/{i}/{i % variants}/{prefix}">'
                for i in range(count)
            )
            body = (f'<!doctype html><meta charset=utf-8><title>test-{key}</title>'
                    f'<link rel="stylesheet" href="/css/{key}"><main>{images}{cards}</main>'
                    f'<script src="/script/{case}/{key}"></script>').encode()
            mime = "text/html; charset=utf-8"
        elif kind == "pixel":
            side = int(parts[1])
            sources = self.server.textured if parts[5] == "dense" else self.server.distinct
            body = sources[int(parts[4])] if side == 1024 else self.server.pixels[side]
            mime = "image/png"
        elif kind == "css":
            body = b"main{color:rgb(5,15,25)}article{display:flex;gap:10px}h2{font-size:16px}"
            mime = "text/css"
        elif kind == "script":
            scratch = 112 if parts[1] == "burst" else 8
            body = (f"window.scratch=new Uint8Array({scratch}*1024*1024);scratch.fill(7);"
                    "const p=document.createElement('p');p.textContent='ready-'+scratch[0];document.body.append(p)").encode()
            if parts[1] == "motion":
                body += (b";window.motion=new Promise(resolve=>{let k=0;function step(){"
                         b"p.style.transform='translateX('+(++k%10)+'px)';"
                         b"if(k==60)resolve(k);else requestAnimationFrame(step)}requestAnimationFrame(step)});")
            mime = "text/javascript"
        else:
            self.send_response(204)
            self.end_headers()
            return
        with self.server.lock:
            self.server.seen.append(kind)
            if kind == "pixel":
                self.server.digests.add(hashlib.sha256(body).digest())
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

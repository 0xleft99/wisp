#!/usr/bin/env python3
"""Paired Wisp application benchmark. Synthetic loopback only, no external services."""
import argparse
import hashlib
import json
import os
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

CASES = "cold warm100 large spa actions wait promise animation cache churn batch10 batch32 promise10".split()
ROWS = "".join(f"<li><span><b>item-{i}</b></span></li>" for i in range(5000))

class Origin(ThreadingHTTPServer):
    request_queue_size = 128
    def get_request(self):
        sock, addr = super().get_request()
        sock.settimeout(10)
        with self.lock:
            self.connections += 1
        return sock, addr

class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def do_GET(self):
        path = self.path.split("?")[0]
        case = path.split("/")[1]
        asset = case == "app.css"
        if case.startswith("batch"):
            time.sleep(.080)
        if asset:
            body = "body{color:rgb(1,2,3)}"
        else:
            title = path.rsplit("/", 1)[-1]
            script = ""
            if case.startswith("batch") or case == "spa":
                ms = 60 if case.startswith("batch") else 450
                script = f"setTimeout(()=>document.querySelector('#result').textContent='dynamic-ready',{ms})"
            elif case == "wait":
                script = "setTimeout(()=>{let p=document.createElement('p');p.id='done';p.textContent='done';document.body.appendChild(p)},750)"
            elif case == "animation":
                script = """window.framesDone=0;let begin=performance.now();
                requestAnimationFrame(function f(){window.framesDone++;
                if(performance.now()-begin<750)requestAnimationFrame(f);else document.title='finished'})"""
            head = '<link rel="stylesheet" href="/app.css">' if case == "cache" else ""
            if case == "animation":
                head += "<style>@keyframes pulse{from{opacity:.4}to{opacity:1}}h1{animation:pulse .2s infinite alternate}</style>"
            rows = ROWS if case in ("large", "spa", "actions") else ""
            body = f"""<!doctype html><meta charset=utf-8><title>{title}</title>{head}
            <main><h1>Verified content</h1><button onclick="if(event.isTrusted)document.title='clicked'">Save</button>
            <div id="result"></div>{rows}</main><script>{script}</script>"""
        data = body.encode()
        with self.server.lock:
            self.server.requests += 1
            self.server.assets += int(asset)
            self.server.payload += len(data)
        self.send_response(200)
        self.send_header("Content-Type", "text/css" if asset else "text/html; charset=utf-8")
        self.send_header("Cache-Control", "public, max-age=3600" if asset else "no-store")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

def measure(exe, case, server, size):
    with server.lock:
        server.connections = server.requests = server.assets = server.payload = 0
    origin = "http://127.0.0.1:%d" % server.server_port
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        start = time.monotonic_ns()
        with subprocess.Popen([str(exe.resolve()), origin, case], stdout=out, stderr=err) as proc:
            _, status, usage = os.wait4(proc.pid, 0)
            proc.returncode = os.waitstatus_to_exitcode(status)
        wall = (time.monotonic_ns() - start) / 1e6
        out.seek(0)
        err.seek(0)
        output, errors = out.read().decode(), err.read().decode(errors="replace")
        if proc.returncode:
            raise RuntimeError((exe.name, case, proc.returncode, output, errors[-1500:]))
        row = json.loads(output.splitlines()[-1])
        assert row["case"] == case and row["digest"] > 0
        if os.environ.get("WISP_PERF_TRACE"):
            for line in errors.splitlines():
                if line.startswith("WISP_PERF "):
                    row["trace"] = json.loads(line[10:])
    with server.lock:
        return dict(row, binary=exe.name, bytes=size, wall_ms=wall,
                    user_ms=usage.ru_utime*1000, sys_ms=usage.ru_stime*1000,
                    cpu_ms=(usage.ru_utime+usage.ru_stime)*1000,
                    rss_mib=usage.ru_maxrss/(1048576 if sys.platform=="darwin" else 1024),
                    requests=server.requests, assets=server.assets, connections=server.connections,
                    payload_bytes=server.payload)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("exe", type=Path, nargs="+")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--cases", nargs="+", choices=CASES+["batch64","resident"], default=CASES)
    args = parser.parse_args()
    assert args.runs > 0 and len(set(p.name for p in args.exe)) == len(args.exe)
    bins = {p: (p.stat().st_size, hashlib.sha256(p.read_bytes()).hexdigest()) for p in args.exe}
    with Origin(("127.0.0.1",0),Handler) as server, args.output.open("x") as records:
        server.lock = threading.Lock()
        threading.Thread(target=server.serve_forever,daemon=True).start()
        for case in args.cases:
            rows = {p: [] for p in bins}
            for i in range(args.runs):
                for exe in (args.exe if i%2 == 0 else reversed(args.exe)):
                    size, sha = bins[exe]
                    row = dict(measure(exe, case, server, size), sha256=sha, run=i)
                    print(json.dumps(row), file=records, flush=True)
                    rows[exe].append(row)
            assert len({r["digest"] for records_for_exe in rows.values() for r in records_for_exe}) == 1, case
            for exe, subset in rows.items():
                print(case, exe.name, " ".join(f"{k}={statistics.median(r[k] for r in subset):.2f}"
                      for k in ("wall_ms","cpu_ms","rss_mib","job_ms","requests","assets","connections")),flush=True)
        server.shutdown()

if __name__ == "__main__":
    main()

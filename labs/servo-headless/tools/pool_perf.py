#!/usr/bin/env python3
"""CPU throughput and sampled aggregate RSS, using only an ephemeral local origin."""
import argparse
import json
import statistics
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        if not self.path.startswith("/cpu/"):
            self.send_response(204)
            self.end_headers()
            return
        index = int(self.path.split("/")[-1])
        data = (f"<!doctype html><main>row-{index}</main>" +
                "<script>let x=17;for(let i=0;i<8000000;i++)"
                "x=(Math.imul(x,1664525)+1013904223)>>>0;document.title=String(x)</script>").encode()
        with self.server.lock:
            self.server.visits.append(index)
        self.send_response(200)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def sample(pid):
    rows = subprocess.check_output(["ps", "-axo", "pid=,ppid=,rss="], text=True)
    # Workers are direct children. Do not retain unrelated process data.
    peers = [int(rss) for p, parent, rss in (line.split() for line in rows.splitlines())
             if pid in (int(p), int(parent))]
    return len(peers), sum(peers) / 1024


def measure(args, server, count):
    with server.lock:
        server.visits = []
    start = time.monotonic()
    proc = subprocess.Popen([str(args.exe.resolve()), str(server.server_port), str(count),
                             str(args.worker.resolve())], stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, text=True)
    peak = children = 0
    try:
        while proc.poll() is None:
            if time.monotonic() - start > 150:
                raise TimeoutError("benchmark timed out")
            processes, rss = sample(proc.pid)
            peak = max(peak, rss)
            children = max(children, processes - 1)
            time.sleep(.025)
        stdout, stderr = proc.communicate()
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
    if proc.returncode:
        raise RuntimeError(stderr[-1000:])
    row = json.loads(stdout.splitlines()[-1])
    assert children == count and sorted(server.visits) == list(range(row["n"]))
    return dict(row, wall_ms=(time.monotonic()-start)*1000, tree_mib=peak, children=children)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("exe", type=Path)
    parser.add_argument("worker", type=Path)
    parser.add_argument("--runs", type=int, default=4)
    args = parser.parse_args()
    groups = {n: [] for n in [0, 1, 2, 4]}
    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server, args.output.open("x") as out:
        server.lock = threading.Lock()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        for i in range(args.runs):
            for n in list(groups)[::1 if i % 2 == 0 else -1]:
                row = measure(args, server, n)
                groups[n].append(row)
                print(json.dumps(dict(row, run=i)), file=out, flush=True)
        server.shutdown()
    for n, rows in groups.items():
        print(n, {k: round(statistics.median(x[k] for x in rows), 2)
                  for k in ["batch_ms", "pages_s", "tree_mib", "wall_ms"]})


if __name__ == "__main__":
    main()

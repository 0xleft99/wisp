#!/usr/bin/env python3
"""Paired process measurements; live RSS at explicit SDK checkpoints, not HWM deltas."""
import argparse
import json
import os
import select
import statistics
import subprocess
import sys
import tempfile
import threading
from pathlib import Path
from heavy_origin import Site


def measure(exe, server, case, n, batches):
    server.reset()
    args = [str(exe.resolve()), str(server.server_port), case, str(n), str(batches)]
    samples = []
    with tempfile.TemporaryFile() as err:
        p = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=err, text=True)
        try:
            while True:
                if not select.select([p.stdout], [], [], 65)[0]:
                    raise TimeoutError(args)
                line = p.stdout.readline()
                if not line:
                    break
                row = json.loads(line)
                row["rss"] = int(subprocess.check_output(
                    ["ps", "-o", "rss=", "-p", str(p.pid)], text=True).strip()) / 1024
                samples.append(row)
                p.stdin.write("ok\n")
                p.stdin.flush()
            _, status, usage = os.wait4(p.pid, 0)
            p.returncode = os.waitstatus_to_exitcode(status)
        finally:
            if p.returncode is None:
                p.kill()
                p.wait()
            p.stdin.close()
            p.stdout.close()
        err.seek(0)
        stderr = err.read().decode(errors="replace")
    if p.returncode:
        raise RuntimeError((args, p.returncode, samples, stderr[-600:]))
    counts = server.counts()
    expected = dict(doc=n*batches, css=n*batches, script=n*batches)
    if case != "small":
        expected["pixel"] = 24*n*batches
    assert expected == counts, (expected, counts)
    variants = len(server.digests)
    assert variants == (24 if case in ("unique", "pixels", "dense", "inspect") else 12 if case == "mixed" else int(case != "small"))
    assert [r["phase"] for r in samples] == ["idle"]+["loaded","closed"]*batches+["idle250","idle2000"]
    loaded = samples[1:-2:2]
    assert all(r["pages"] == n+1 for r in loaded)
    assert samples[-1]["pages"] == samples[0]["pages"] == 1
    ms = sum(r["read_ms"] for r in loaded)
    trace = [json.loads(s[10:]) for s in stderr.splitlines() if s.startswith("WISP_PERF ")]
    return dict(exe=exe.name, case=case, n=n, batches=batches, counts=counts, variants=variants, samples=samples,
                digest=sum(r["digest"] for r in loaded), read_ms=ms, pages_s=n*batches*1000/ms,
                close_ms=sum(r["close_ms"] for r in samples if r["phase"]=="closed"),
                cpu_ms=(usage.ru_utime+usage.ru_stime)*1000, peak=usage.ru_maxrss/(1048576 if sys.platform=="darwin" else 1024),
                loaded=loaded[-1]["rss"], closed=samples[-3]["rss"], after250=samples[-2]["rss"],
                after2000=samples[-1]["rss"], trace=trace, exit=p.returncode, stderr=stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("exe", nargs="+", type=Path)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--jobs", nargs="+", default=["heavy:1:1", "heavy:3:1", "heavy:1:5"])
    a = parser.parse_args()
    assert len(set(f.name for f in a.exe)) == len(a.exe) and a.runs > 0
    with Site() as server, a.output.open("x") as out:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        for job in a.jobs:
            case, n, batches = job.split(":")
            groups = {p: [] for p in a.exe}
            for i in range(a.runs):
                for p in a.exe[::1 if i%2==0 else -1]:
                    r = measure(p, server, case, int(n), int(batches))
                    groups[p].append(r)
                    print(json.dumps(dict(r, run=i)), file=out, flush=True)
            assert len({r["digest"] for group in groups.values() for r in group}) == 1
            for p, rows in groups.items():
                print(job, p.name, {k:round(statistics.median(r[k] for r in rows),2)
                      for k in ("read_ms","pages_s","cpu_ms","peak","loaded","closed","after250","after2000","close_ms")}, flush=True)
        server.shutdown()


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Compare alternating measurements from perf.py without dropping slow runs."""
import argparse
import hashlib
import json
from collections import defaultdict
from pathlib import Path
from statistics import median

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('input',type=Path)
    parser.add_argument('left')
    parser.add_argument('right')
    args=parser.parse_args()
    groups=defaultdict(lambda:defaultdict(list))
    identity={}
    for line in args.input.read_text().splitlines():
        row=json.loads(line)
        name=row["binary"]
        fingerprint=(row["bytes"],row["sha256"])
        if fingerprint!=identity.setdefault(name,fingerprint):
            raise ValueError("mixed builds: "+name)
        if "trace" in row:
            raise ValueError("traces must not be mixed with timing data")
        groups[row["case"]][name].append(row)
    print(f"# {args.left} → {args.right}")
    print("\nInput SHA-256:",hashlib.sha256(args.input.read_bytes()).hexdigest(),"\n")
    for name in (args.left,args.right):
        size,sha=identity[name]
        print(f"- {name}: {size:,} B ({size/1048576:.2f} MiB), SHA-256 {sha}")
    print("\nMedians of paired process runs; wall includes launch/teardown. CPU is user + system.")
    print("Batch P95 is the 95th percentile of completion offsets from job start, not request service time.\n")
    print("| workload | runs | wall ms | CPU ms | peak MiB | job ms | P95 completion ms | jobs/s |")
    print("|---|---:|---:|---:|---:|---:|---:|---:|")
    for case,by_name in groups.items():
        left,right=by_name[args.left],by_name[args.right]
        if not left or not right or [r['run'] for r in left]!=[r['run'] for r in right]:
            raise ValueError("missing pair: "+case)
        if len({(r["digest"],r["n"]) for r in left+right})!=1:
            raise ValueError("different work: "+case)
        def metric(key,rows):
            return median((r["n"]*1000/r["job_ms"] if key=="rate" else r[key]) for r in rows)
        def pair(key):
            if key=="p95_completion_ms" and not case.startswith("batch"):
                return "—"
            a,b=metric(key,left),metric(key,right)
            return f"{a:.2f} → {b:.2f} ({(b/a-1)*100:+.1f}%)" if a else f"0 → {b:.2f}"
        cells=[case,str(len(left))]+[pair(key) for key in ("wall_ms","cpu_ms","rss_mib","job_ms","p95_completion_ms","rate")]
        print("| "+" | ".join(cells)+" |")
if __name__=="__main__":
    main()

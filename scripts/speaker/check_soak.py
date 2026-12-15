"""Validate the continuity of one speaker session. Input is soak.py's CSV."""
import argparse
import csv
import json
from math import ceil


def report(rows, seconds):
    if len(rows) < 2:
        raise ValueError("Need at least two samples")

    def column(name):
        return [float(row[name]) for row in rows]

    def changes(name):
        values = column(name)
        return [b - a for a, b in zip(values, values[1:])]

    elapsed = float(rows[-1]["elapsed"]) - float(rows[0]["elapsed"])
    gaps = changes("elapsed")
    played = changes("read")
    sent = changes("bytes_out")
    rtt = sorted(column("rtt_ms"))
    issues = []
    if elapsed < seconds - 0.1 or min(gaps) <= 0 or max(gaps) > 7.5:
        issues.append("incomplete sample coverage")
    if len({(r["pid"], r["stream"]) for r in rows}) != 1:
        issues.append("stream changed")
    if set(column("channels")) != {2}:
        issues.append("unexpected channel count")
    if max(column("xruns")) or min(played) <= 0 or min(sent) <= 0:
        issues.append("xrun or stall")
    if elapsed <= 0 or abs(sum(played) / elapsed - 48000) > 480:
        issues.append("unexpected playback rate")
    return dict(seconds=round(elapsed, 3), samples=len(rows), played_frames=int(sum(played)),
                frames_per_second=round(sum(played) / elapsed, 2) if elapsed > 0 else None,
                xruns=int(max(column("xruns"))), max_sample_gap_s=round(max(gaps), 3),
                sent_bytes=int(sum(sent)), retransmitted_bytes=int(sum(changes("retransmitted"))),
                tcp_rtt_p95_ms=rtt[ceil(0.95 * len(rows))-1], tcp_rtt_max_ms=max(rtt), issues=issues)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv")
    parser.add_argument("--seconds", type=int, default=1800)
    args = parser.parse_args()
    with open(args.csv) as file:
        result = report(list(csv.DictReader(file)), args.seconds)
    print(json.dumps(result, indent=2))
    raise SystemExit(bool(result["issues"]))

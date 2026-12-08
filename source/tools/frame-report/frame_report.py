"""Summarize Larp windows. A median of window P95s is not a global percentile."""
import argparse
import csv
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import statistics

HOST = {
    "ms": r"fps, ([\d.]+) ms/frame",
    "prep": r"\(([\d.]+) ms preparing",
    "draws": r"(\d+) draws/frame",
    "dropped": r"dropped per frame: ([\d.]+)",
}
CARD = {
    "gpu": r"graphics queue ([\d.]+) ms",
    "unsent": r"a submission not yet sent ([\d.]+)",
    "queued": r"a submission sent and not begun ([\d.]+)",
    "copy_wait": r"behind a wait for the copy queue ([\d.]+)",
    "bvh": r"ray-tracing structure builds ([\d.]+)",
}
MEMORY = re.compile(
    r"the card's own in use (\d+) MB of a budget of (\d+) MB, "
    r"the PC's shared with the card in use (\d+) MB of (\d+) MB"
)
PAGER = re.compile(
    r"streamed memory: (\d+) refusals? of [\d.]+ MB in all for the title's budget "
    r"and (\d+) of [\d.]+ MB for room in the arena (since the start|in the last \d+ s)"
)


def number(line, pattern):
    match = re.search(pattern, line)
    return float(match[1]) if match else None


def timestamp(text):
    """Parse an explicitly zoned log or CLI timestamp at microsecond precision."""
    match = re.fullmatch(
        r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(?:\.(\d{1,6}))?(Z|[+-](?:[01]\d|2[0-3]):[0-5]\d)",
        text,
    )
    if not match:
        raise ValueError(f"expected ISO timestamp with Z or ±HH:MM, got {text!r}")
    clock, fraction, zone = match.groups()
    # Python 3.9 needs a numeric offset and a three- or six-digit fraction.
    if fraction:
        clock += "." + fraction.ljust(6, "0")
    try:
        return datetime.fromisoformat(clock + zone.replace("Z", "+00:00")).astimezone(timezone.utc)
    except (ValueError, OverflowError) as exc:
        raise ValueError(f"invalid timestamp {text!r}") from exc


def log_timestamp(line):
    # Tracing can emit nanoseconds; datetime stores microseconds.
    token = line.split(maxsplit=1)[0]
    return timestamp(re.sub(r"(\.\d{6})\d{1,3}(?=Z|[+-]\d\d:\d\d$)", r"\1", token))


def windows(lines, start=None, end=None):
    row = None
    for lineno, raw in enumerate(lines, 1):
        line = re.sub(r"\x1b\[[0-9;]*m", "", raw)
        if "times between presents over " in line:
            if row and row.get("ms"):
                yield row
            row = None
            try:
                instant = log_timestamp(line)
            except ValueError as exc:
                raise ValueError(f"line {lineno}: {exc}") from exc
            if (start is not None and instant < start) or (end is not None and instant >= end):
                continue
            count = number(line, r"presents over (\d+)")
            if not count or any(number(line, key + r" ([\d.]+)") is None
                                for key in ("median", "95th percentile", "longest")):
                continue
            row = dict(
                utc=instant.isoformat().replace("+00:00", "Z"),
                frames=int(count),
                p50=number(line, r"median ([\d.]+)"),
                p95=number(line, r"95th percentile ([\d.]+)"),
                p99=number(line, r"99th(?: percentile)? ([\d.]+)"),
                worst=number(line, r"longest ([\d.]+)"),
            )
        elif row and "dropped per frame:" in line and "ms" not in row:
            row.update({k: number(line, p) for k, p in HOST.items()})
        elif row and "card's time by what ran" in line:
            count = number(line, r"per frame over (\d+) frames")
            if count == row["frames"]:
                row.update({k: number(line, p) for k, p in CARD.items()})
    if row and row.get("ms"):
        yield row


def summarize(rows):
    if not rows:
        raise ValueError("No matching complete windows")

    def average(key):
        # Only the heaviest zones are printed. Missing is different from zero.
        pairs = [(r[key], r["frames"]) for r in rows if r.get(key) is not None]
        if not pairs:
            return None
        return round(sum(x * w for x, w in pairs) / sum(w for _, w in pairs), 3)

    metrics = {k: average(k) for k in (*HOST, *CARD)}
    return dict(
        start=rows[0]["utc"],
        end=rows[-1]["utc"],
        windows=len(rows),
        frames=sum(r["frames"] for r in rows),
        fps=round(1000 / metrics["ms"], 2),
        median_window_p95=statistics.median(r["p95"] for r in rows),
        median_window_p99=statistics.median(
            [r["p99"] for r in rows if r.get("p99") is not None]
        ) if any(r.get("p99") is not None for r in rows) else None,
        worst=max(r["worst"] for r in rows),
        **metrics,
        coverage={k: sum(r.get(k) is not None for r in rows) for k in metrics},
    )


def streaming_reports(lines, start, end):
    """Keep telemetry separate from frame windows; pager intervals need not align."""
    memory, pager = [], []
    for raw in lines:
        line = re.sub(r"\x1b\[[0-9;]*m", "", raw)
        mem, refused = MEMORY.search(line), PAGER.search(line)
        if not (mem or refused):
            continue
        instant = log_timestamp(line)
        if not start <= instant < end:
            continue
        utc = instant.isoformat().replace("+00:00", "Z")
        if mem:
            fields = ("local_mib", "local_budget_mib", "shared_mib", "shared_budget_mib")
            memory.append(dict(utc=utc, **dict(zip(fields, map(int, mem.groups())))))
        if refused:
            pager.append(dict(
                utc=utc, budget_refusals=int(refused[1]),
                arena_refusals=int(refused[2]), interval=refused[3],
            ))
    return dict(
        peak_sampled_local_mib=max((r["local_mib"] for r in memory), default=None),
        peak_sampled_shared_mib=max((r["shared_mib"] for r in memory), default=None),
        memory_samples=memory,
        pager_reports=pager,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("start", help="inclusive ISO timestamp with Z or a numeric offset")
    parser.add_argument("end", help="exclusive ISO timestamp with Z or a numeric offset")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        start, end = timestamp(args.start), timestamp(args.end)
        if start >= end:
            parser.error("start must be earlier than end")
        with args.log.open(encoding="utf-8", errors="replace") as src:
            rows = list(windows(src, start, end))
            src.seek(0)
            streaming = streaming_reports(src, start, end)
    except (ValueError, OSError) as exc:
        parser.error(str(exc))
    if not rows:
        parser.error("No complete windows in this UTC range")
    result = summarize(rows)
    result["streaming"] = streaming
    if any(args.output.with_suffix(ext).exists() for ext in (".csv", ".json")):
        parser.error("Choose a new output name")
    with args.output.with_suffix(".csv").open("x", newline="", encoding="utf-8") as dest:
        writer = csv.DictWriter(dest, fieldnames=list(dict.fromkeys(k for r in rows for k in r)))
        writer.writeheader()
        writer.writerows(rows)
    out = json.dumps(result, indent=2)
    with args.output.with_suffix(".json").open("x", encoding="utf-8") as dest:
        dest.write(out + "\n")
    print(out)

"""Optional Linux CPU accounting for threads present at both endpoints."""
from collections import Counter
import os
from pathlib import Path
import time


def parse_task(stat):
    # comm can contain whitespace, newlines and parentheses. starttime
    # distinguishes a recycled thread ID from the original worker.
    prefix, fields = stat.rsplit(")", 1)
    tid, name = prefix.split("(", 1)
    fields = fields.split()
    return (int(tid), int(fields[19])), (name, int(fields[11]) + int(fields[12]))


def snapshot(pid):
    tasks = {}
    for entry in Path(f"/proc/{pid}/task").iterdir():
        try:
            key, value = parse_task((entry / "stat").read_text(errors="replace"))
        except (FileNotFoundError, ProcessLookupError):
            continue
        tasks[key] = value
    if not any(tid == pid for tid, _ in tasks):
        raise RuntimeError("missing main thread")
    return tasks


def delta(before, after, pid, elapsed, hz):
    groups = Counter()
    for key in before.keys() & after.keys():
        name, start = before[key]
        last, end = after[key]
        if end < start:
            raise ValueError("thread CPU counters decreased")
        label = "[main]" if key[0] == pid else name if name == last else "[renamed]"
        groups[label] += end - start
    return {
        "seconds": elapsed, "ticks_per_second": hz,
        "departed": len(before.keys() - after.keys()),
        "new": len(after.keys() - before.keys()),
        "percent": {k: v * 100 / hz / elapsed for k, v in sorted(groups.items())},
    }


def process(pid):
    return parse_task(Path(f"/proc/{pid}/stat").read_text(errors="replace"))


def ticks_used(before, after):
    key, (name, ticks) = before
    end_key, (end_name, end_ticks) = after
    if key != end_key or name != end_name or end_ticks < ticks:
        raise ValueError("process changed or CPU counters decreased")
    return end_ticks - ticks


def sample(pid, display=None):
    hz = os.sysconf("SC_CLK_TCK")
    before = snapshot(pid)
    if display:
        if pid == display[0][0]:
            raise ValueError("display PID must differ from player PID")
        server = process(display[0][0])
        ticks_used(display, server)  # Check identity across trials.
        player = process(pid)
    start = time.monotonic()
    time.sleep(8)
    elapsed = time.monotonic() - start
    if display:
        player_cpu = ticks_used(player, process(pid)) * 100 / hz / elapsed
        server_cpu = ticks_used(server, process(display[0][0])) * 100 / hz / elapsed
    profile = delta(before, snapshot(pid), pid, time.monotonic() - start, hz)
    if display:
        profile["display_sample"] = dict(
            seconds=elapsed, server=server[1][0], player_percent=player_cpu,
            server_percent=server_cpu, combined_percent=player_cpu + server_cpu,
        )
    return profile

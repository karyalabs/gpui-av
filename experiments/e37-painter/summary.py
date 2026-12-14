"""Compare renderer runs and verify every GPUI measurement with the E35 packet audit."""
from pathlib import Path
import json
import runpy
from statistics import median
import sys

audit = runpy.run_path(str(Path(__file__).resolve().parents[1] / "e35-accounting/compare.py"))


def summarize(path, index):
    rows = [r for r in map(json.loads, path.read_text().splitlines())
            if r.get("build") in ("before", "stock", "after", "patched")]
    for r in rows:
        result = audit["audit"](r, index)
        r.update(result)
        r["pss_mib"] = r["active_memory"]["pss_kib"] / 1024
        if len(r["seek_picture_error_ms"]) != 20 or any(
                e is None or e >= 1000 / 24 for e in r["seek_picture_error_ms"]):
            raise ValueError("missing or inaccurate seek")
        print(r["build"], round(r["cpu_percent"], 2), round(r["rss_mib"], 2),
              r["presented"], r["dropped"], result)
    if len(rows) != 8:
        raise ValueError("expected four pairs")
    pairs = []
    for x, y in zip(rows[::2], rows[1::2]):
        a, b = sorted([x, y], key=lambda r: r["build"] in ("after", "patched"))
        if a["build"] not in ("stock", "before") or b["build"] not in ("after", "patched"):
            raise ValueError("mismatched pair")
        pairs.append((a, b))
    for group in zip(*pairs):
        print(group[0]["build"])
        for field in ("cpu_percent", "combined_percent", "rss_mib", "pss_mib",
                      "max_drift_ms", "first_picture_ms", "paused_cpu_percent",
                      "seek_p95_ms", "after_drop_mib"):
            if field in group[0]:
                print(field, round(median(r[field] for r in group), 2))
        for field in ("presented", "dropped", "span"):
            print(field, sum(r[field] for r in group))
        print("max absolute residual", max(abs(r["residual"]) for r in group))
    for key in ("cpu_percent", "rss_mib"):
        changes = [b[key] - a[key] for a, b in pairs]
        print(key, "median change", round(median(changes), 2),
              "lower in", sum(x < 0 for x in changes), "pairs")


if __name__ == "__main__":
    timestamps = audit["timestamps"]()
    for arg in sys.argv[1:]:
        summarize(Path(arg), timestamps)

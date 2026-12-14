"""Pool the sound trials after correcting for the reversed second series."""
import json
from pathlib import Path
import runpy
import sys


def report(directory, labels="preload / on demand"):
    audit = runpy.run_path(str(Path("experiments/e45-sampling/audit.py")))
    index = audit["e44"]["video"]["timestamps"]()
    combined = []
    for file in ("warm.jsonl", "reversed.jsonl"):
        rows = list(map(json.loads, (directory / file).read_text().splitlines()))
        pairs = audit["audit"](rows, index)
        if len(pairs) != 4:
            raise ValueError("unmatched pairs, inspect the individual runs")
        if file == "reversed.jsonl":
            pairs = [dict(before=p["after"], after=p["before"]) for p in pairs]
        print(file, labels)
        audit["summarize"](pairs)
        combined.extend(pairs)
    print("pooled", labels)
    audit["summarize"](combined)


if __name__ == "__main__":
    report(Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent)

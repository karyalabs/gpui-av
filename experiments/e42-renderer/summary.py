"""Apply E41's run-order and packet checks to the visible E42 trials."""
from pathlib import Path
import runpy

HERE = Path(__file__).resolve().parent
paired = runpy.run_path(str(HERE.parent / "e41-combined/summary.py"))


def main():
    index = paired["audit"]["timestamps"]()
    first, second = [paired["load"](path, True, index) for path in (HERE, HERE / "repeat")]
    for label, rows in [("first", first), ("repeat", second), ("pooled", first + second)]:
        for stall in (0, 800):
            print(label, "stall ms", stall)
            paired["summary"]([row for row in rows if row["stall_ms"] == stall], True)


if __name__ == "__main__":
    main()

"""Recompute the Mac run from the CSV files in this directory."""
import csv
import statistics
from pathlib import Path


def read(name):
    with Path(__file__).with_name(name).open() as stream:
        return [{k: float(v) for k, v in row.items()} for row in csv.DictReader(stream)]


def describe(label, series):
    print(label, "min / median / max / first 60 median / last 60 median",
          *[round(x, 3) for x in (min(series), statistics.median(series), max(series),
                                  statistics.median(series[:60]), statistics.median(series[-60:]))])


samples = read("playback.csv")
resources = read("resources.csv")
last = samples[-1]
assert last["seconds"] >= 3600 and len(samples) == len(resources) == 722
for a, b in zip(samples, samples[1:]):
    assert b["seconds"] > a["seconds"] and b["presented"] > a["presented"]
    assert b["skipped"] >= a["skipped"]
total = last["presented"] + last["skipped"]
print(last["seconds"], "s", last["presented"], "presented", last["skipped"], "skipped",
      round(100 * last["skipped"] / total, 4), "%", last["max_drift_ms"], "ms max drift")
describe("Footprint MiB", [r["physical_footprint_bytes"] / 2**20 for r in resources])
describe("Descriptors", [r["descriptors"] for r in resources])
describe("RSS MiB", [s["rss_mib"] for s in samples])
describe("CPU %", [s["cpu_percent"] for s in samples])
# Select the nearest five-second sample at each nominal minute boundary.
minutes = [{"presented": 0, "skipped": 0}]
for minute in range(1, 61):
    minutes.append(min(samples, key=lambda row: abs(row["seconds"] - minute * 60)))
percentages = []
for a, b in zip(minutes, minutes[1:]):
    missed = b["skipped"] - a["skipped"]
    percentages.append(100 * missed / (b["presented"] - a["presented"] + missed))
print(sum(x >= 1 for x in percentages), "of 60 minutes at or above 1% skipped",
      "worst minute", percentages.index(max(percentages)) + 1, round(max(percentages), 3), "%")

skips = read("skips.csv")
lost = sum(int(row["skipped_frames"]) for row in skips)
unrequested = sum(int(row["missing_request_slots"]) for row in skips)
print("Trace", len(skips), "gaps", lost, "skipped frames",
      unrequested, "without a corresponding request")
for row in skips:
    # The output reports whole microseconds truncated from a 60 fps time base.
    before = round(row["previous_buffer_us"] * 60 / 1_000_000)
    after = round(row["buffer_us"] * 60 / 1_000_000)
    assert after - before - 1 == row["skipped_frames"]
    assert 0 <= row["missing_request_slots"] <= row["skipped_frames"]

with Path(__file__).with_name("counter.csv").open() as stream:
    counters = list(csv.DictReader(stream))
for label in ("count1", "count2", "isolated1", "isolated2"):
    rows = [r for r in counters if r["run"] == label]
    assert rows
    expected = actual = 0
    for row in rows:
        before = round(int(row["previous_pts_us"]) * 60 / 1_000_000)
        after = round(int(row["pts_us"]) * 60 / 1_000_000)
        increment = int(row["counter_increment"])
        if label.startswith("isolated"):
            assert increment == after - before - 1
        expected += after - before - 1
        actual += increment
    print(label, actual, "of", expected, "skips counted")

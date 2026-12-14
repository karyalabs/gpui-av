"""E53. Counterbalance four worker policies using E52's media and playback protocol."""
from pathlib import Path
from types import SimpleNamespace
import sys

sys.path.insert(0, str(Path("experiments/e52-mkv").resolve()))
import trials

MODES = ["auto", "decoder", "convert", "both"]
# Each policy occurs once in each position. Every ordered pair of
# different policies occurs once within a four-process block.
BLOCKS = [[MODES[i] for i in order] for order in
          ((0, 1, 3, 2), (1, 2, 0, 3), (2, 3, 1, 0), (3, 0, 2, 1))]


def run(clip, folder, video):
    binaries = {label: folder / label / ("pacing" if video else "backend") for label in MODES}
    if len({trials.sha256(p.read_bytes()).digest() for p in binaries.values()}) != 4:
        raise ValueError("expected four distinct builds")
    trials.ORDER = sum(BLOCKS, [])
    trials.run(SimpleNamespace(clip=clip, video=video, before=binaries["auto"],
                               after=binaries["both"], **binaries))


if __name__ == "__main__":
    run(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3] == "video")

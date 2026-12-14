"""Apply the E38 full-window comparison to the stream copy."""
from pathlib import Path
import runpy
import sys

from trials import HERE, verify

clip, before, after = map(Path, sys.argv[1:])
verify(clip)
pixels = runpy.run_path(str(HERE.parent / "e38-occlusion/pixels.py"))
pixels["audit"]["CLIP"] = clip
reference = None
for label, binary in (("before", before), ("after", after)):
    for mode in ("open", "covered", "clipped"):
        frames = pixels["sample"](binary, mode)
        print(label, mode)
        if reference is None:
            reference = frames
        pixels["check"](reference, frames, mode)

"""Linux resident mappings by library. Never record addresses or full paths."""
from collections import Counter
from pathlib import Path
import re


def summarize(maps, executable):
    pss = Counter()
    for mapping in maps:
        name = Path(mapping.path).name
        if mapping.path == executable:
            key = "[executable]"
        elif not mapping.path.startswith("/"):
            key = "[anonymous or special]"
        elif re.fullmatch(r"lib[\w.+-]+\.so(?:\.\d+)*", name):
            key = name
        else:
            key = "[other paths]"
        pss[key] += mapping.pss // 1024
    if not pss["[executable]"]:
        raise ValueError("cannot locate executable mappings")
    return dict(pss.most_common())


def sample(proc):
    return summarize(proc.memory_maps(grouped=False), proc.exe())

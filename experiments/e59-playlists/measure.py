"""Run the same in-module simulated live playlist on two remux revisions."""
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
SRC = Path("crates/gpui-av-remux/src")


def build(folder, revision):
    folder.mkdir()
    for path in SRC.glob("*.rs"):
        body = subprocess.check_output(["git", "show", f"{revision}:{path}"]) if revision else path.read_bytes()
        (folder / path.name).write_bytes(body)
    with (folder / "proxy.rs").open("a") as f:
        f.write((HERE / "probe.rs").read_text())
    with (folder / "gpui_av_remux.rs").open("a") as f:
        f.write("\nfn main() { proxy::measure() }\n")
    subprocess.run(["rustc", "--edition=2024", "-O", "gpui_av_remux.rs", "-o", "probe"],
                   cwd=folder, check=True)


def sample(binary, case):
    with subprocess.Popen([binary, case], stdout=subprocess.PIPE, text=True) as child:
        output = child.stdout.read()
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
        if child.returncode:
            raise ValueError("probe failed")
    digest, rss = output.split()
    return dict(digest=digest, rss_kib=int(rss),
                cpu_ms=1000 * (usage.ru_utime + usage.ru_stime))


if __name__ == "__main__":
    with TemporaryDirectory() as temp:
        root = Path(temp)
        build(root / "before", sys.argv[1])
        build(root / "after", None)
        for case in ("bare", "signed"):
            for label in ["before", "after", "after", "before"] * 4:
                print(json.dumps(dict(case=case, label=label, **sample(root / label / "probe", case))),
                      flush=True)

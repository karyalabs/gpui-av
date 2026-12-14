"""Check each public entry point in isolation, before Cargo feature unification."""
import subprocess


def check(package, feature, expected):
    args = ["cargo", "tree", "--locked", "-p", package, "-e", "normal",
            "--prefix", "none", "--format", "{p}|{f}"]
    if feature:
        args += ["--features", feature]
        if package == "gpui-av-platform":
            args.append("--no-default-features")
    tree = subprocess.check_output(args, text=True)
    lines = [line for line in tree.splitlines() if line.startswith("gpui-av-gstreamer ")]
    if not lines:
        raise ValueError(f"{package} {feature}: missing GStreamer")
    for line in lines:
        selected = set(line.split("|", 1)[1].split(","))
        if selected & {"planar", "short-queue", "mkv-workers"} != expected:
            raise ValueError(f"{package} {feature}: {line}")
    print(package, feature or "default", sorted(expected))


if __name__ == "__main__":
    for package in ("gpui-av-platform", "gpui-av-player"):
        check(package, None, set())
        check(package, "gstreamer-planar", {"planar"})
        check(package, "gstreamer-low-memory", {"planar", "short-queue", "mkv-workers"})

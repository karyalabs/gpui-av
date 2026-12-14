"""Exercise the packaged transport against a disposable loopback server."""
from functools import partial
from http.server import ThreadingHTTPServer
from pathlib import Path
import os
import shutil
import subprocess
import tempfile
import threading
import time

from serve import Handler


def main():
    binary = Path(os.getenv("CARGO_TARGET_DIR", "target")) / "debug/desktop-smoke"
    clip = Path("clips/real/Big Buck Bunny.mp4")
    with tempfile.TemporaryDirectory() as folder:
        shutil.copyfile(clip, Path(folder) / "clip.mp4")
        # Remux the same sample with short keyframe-aligned segments.
        subprocess.run([
            "ffmpeg", "-nostdin", "-v", "error", "-i", str(clip.resolve()),
            "-t", "15", "-c", "copy", "-hls_time", "2", "-hls_playlist_type", "vod",
            "clip.m3u8",
        ], check=True, cwd=folder)
        requests = []
        work = Path(folder)
        expired = threading.Event()

        class RecordingHandler(Handler):
            def handle(self):
                # A seek can abandon a keep-alive connection while the
                # fixture is waiting for its next request.
                try:
                    super().handle()
                except (ConnectionResetError, BrokenPipeError):
                    pass

            def do_GET(self):
                requests.append((self.path, self.headers.get("Range"),
                                 self.headers.get("Authorization") is not None))
                if self.path == "/private/stall.mp4":
                    if self.headers.get("Authorization") != "Bearer lab":
                        return self.answer(401)
                    (work / "requested").touch()
                    deadline = time.monotonic() + 20
                    while not (work / "release").exists():
                        if time.monotonic() >= deadline:
                            expired.set()
                            break
                        time.sleep(0.02)
                    try:
                        return self.answer(401)
                    finally:
                        (work / "answered").touch()
                super().do_GET()

        handler = partial(RecordingHandler, folder=folder, app=None, token="lab", log=False)
        with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                subprocess.run([binary, "cancel", str(server.server_port),
                                "private/stall.mp4", folder], check=True, timeout=45)
                if expired.is_set():
                    raise RuntimeError("replacement waited for stalled request")
                for mode, route in [
                    ("denied", "private/clip.mp4"),
                    ("http", "moved/clip.mp4"),
                    ("http", "hop/clip.mp4"),
                    ("http", "private/clip.m3u8"),
                ]:
                    print(mode, route, flush=True)
                    subprocess.run([binary, mode, str(server.server_port), route],
                                   check=True, timeout=100)
            finally:
                (work / "release").touch()
                server.shutdown()
                thread.join()

        if not any(path == "/private/clip.mp4" and span and auth
                   for path, span, auth in requests):
            raise RuntimeError("no authenticated MP4 range")
        if not any(path.startswith("/open/") for path, _, _ in requests):
            raise RuntimeError("cross-origin redirect was not followed")
        if any(auth == path.startswith("/open/") for path, _, auth in requests):
            raise RuntimeError("credentials did not follow the origin rule")
        if not any(path.endswith(".ts") for path, _, _ in requests):
            raise RuntimeError("no HLS segment request")
        print(f"Checked {len(requests)} requests")


if __name__ == "__main__":
    main()

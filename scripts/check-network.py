"""Exercise the packaged transport against a disposable loopback server."""
from functools import partial
from http.server import ThreadingHTTPServer
from pathlib import Path
import os
import shutil
import subprocess
import tempfile
import threading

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

        class RecordingHandler(Handler):
            def handle(self):
                # A seek can abandon a keep-alive connection while the
                # fixture is waiting for its next request.
                try:
                    super().handle()
                except ConnectionResetError:
                    pass

            def do_GET(self):
                requests.append((self.path, self.headers.get("Range"),
                                 self.headers.get("Authorization") is not None))
                super().do_GET()

        handler = partial(RecordingHandler, folder=folder, app=None, token="lab", log=False)
        with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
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

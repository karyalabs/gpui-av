import unittest
from unittest.mock import patch

import verify as v


class Selection(unittest.TestCase):
    def matrix(self, *paths):
        return {row["os"]: set(row["checks"]) for row in v.select(paths)["matrix"]}

    def test_evidence(self):
        self.assertEqual(v.select(["docs/spec.md", "experiments/e68/report.py"]),
                         {"packages": [], "scripts": [], "matrix": [], "native": []})

    def test_native(self):
        tracks = v.select(["crates/gpui-av-avfoundation/src/macos/tracks.rs"])
        self.assertEqual(tracks["native"], [v.MAC])
        self.assertFalse(v.needs_http(tracks))
        self.assertTrue(v.needs_http(v.select(["crates/gpui-av-avfoundation/src/macos/loader.rs"])))
        self.assertEqual(v.select(["scripts/make-clips.sh"])["native"], [v.WIN])
        self.assertEqual(v.select(["scripts/check-network.py"])["native"], [])

    def test_session(self):
        self.assertEqual(self.matrix("crates/gpui-av-avfoundation/src/macos/session.rs"),
                         {v.MAC: v.TRANSPORT})

    def test_union(self):
        self.assertEqual(self.matrix("crates/gpui-av-avfoundation/src/macos/tracks.rs",
                                     "scripts/check-network.py", "scripts/check-output.py"),
                         {v.MAC: {"network", "tracks"}, v.WIN: {"network"},
                          v.LINUX: {"network", "output"}})

    def test_shared_and_unknown(self):
        for path in ("Cargo.lock", "crates/gpui-av/src/player.rs", "crates/new/src/lib.rs"):
            self.assertEqual(self.matrix(path), {v.MAC: v.TRANSPORT, v.WIN: v.TRANSPORT,
                                                 v.LINUX: v.TRANSPORT | {"decoder", "output"}})

    def test_platforms(self):
        self.assertEqual(set(self.matrix("crates/gpui-av-remux/src/lib.rs")), {v.MAC, v.WIN})
        self.assertEqual(set(self.matrix("crates/gpui-av-gstreamer/src/x11.rs")), {v.LINUX})
        self.assertEqual(self.matrix("crates/gpui-av-mediafoundation/src/http.rs"),
                         {v.WIN: {"network"}})
        self.assertFalse(self.matrix("crates/gpui-av-player/src/lib.rs", "lab/src/main.rs"))

    @patch("verify.changes")
    def test_event_ranges(self, changes):
        v.event_paths({"pull_request": {"base": {"sha": "a"}, "head": {"sha": "b"}}})
        changes.assert_called_once_with("a", "b")
        v.event_paths({"before": "c", "after": "d"})
        changes.assert_called_with("c", "d", direct=True)
        self.assertEqual(set(self.matrix(*v.event_paths({}))), set(v.ALL))

    @patch("verify.run")
    def test_docs_and_foreign_backends_skip_linux_rust_tests(self, run):
        v.rust(v.select(["docs/spec.md", "crates/gpui-av-avfoundation/src/lib.rs"]), v.LINUX)
        run.assert_not_called()

    @patch("verify.run")
    def test_routine(self, run):
        v.desktop(v.TRANSPORT)
        self.assertEqual(run.call_args.kwargs, {"GPUI_AV_CYCLES": "10"})
        self.assertNotIn("--soak", str(run.call_args_list))

    @patch("verify.git", side_effect=[b"abc\n", b"old\0new\0", b"untracked\nfile\0"])
    def test_worktree(self, git):
        self.assertEqual(v.changes("origin/main"), ["old", "new", "untracked\nfile"])
        self.assertIn("--no-renames", git.call_args_list[1].args)


if __name__ == "__main__":
    unittest.main()

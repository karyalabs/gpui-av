from types import SimpleNamespace
import unittest

import modules


class ModuleTests(unittest.TestCase):
    def test_mapping_totals_are_kib_without_private_paths(self):
        maps = [SimpleNamespace(path=p, pss=2048) for p in (
            "/tmp/demo", "/lib/libx.so.0.4", "/lib/libx.so.0.4",
            "/home/me/private.mp4", "[heap]", "[anon]", "/lib/libgstcore.so",
        )]
        self.assertEqual(modules.summarize(maps, "/tmp/demo"), {
            "[executable]": 2, "libx.so.0.4": 4, "[other paths]": 2,
            "[anonymous or special]": 4, "libgstcore.so": 2,
        })
        with self.assertRaises(ValueError):
            modules.summarize(maps, "/tmp/missing")

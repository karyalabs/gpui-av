"""Offline installer checks. Run after cargo fetch with Python 3.12+."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[1]


class PrepareRenderer(unittest.TestCase):
    def test_bad_cache_never_installs(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            archive = directory / "registry/cache/mock/gpui-pre-wgpu-0.3.16.crate"
            archive.parent.mkdir(parents=True)
            archive.write_bytes(b"invalid")
            output = directory / "destination"
            result = subprocess.run(
                [sys.executable, ROOT / "scripts/prepare-gpui.py", "--offline", output],
                env=dict(os.environ, CARGO_HOME=tmp), capture_output=True,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b"No verified", result.stderr)
            self.assertFalse(output.exists())

    def test_composition_experiment_does_not_recycle_textures(self):
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "shader renderer"
            script = ROOT / "experiments/e18-composition/prepare.py"
            subprocess.run([sys.executable, script, dest], check=True)
            atlas = (dest / "src/wgpu_atlas.rs").read_text()
            self.assertIn("mip_level_count: 1,", atlas)
            self.assertNotIn("Modified by gpui-av", atlas)
            shader = (dest / "src/shaders.wgsl").read_text()
            self.assertIn("textureSampleLevel(t_sprite, s_sprite, input.tile_position, 0.0)", shader)
            self.assertEqual((dest / "LICENSE-APACHE").read_bytes(), (ROOT / "patches/LICENSE-APACHE").read_bytes())

    def test_variants_select_only_requested_changes(self):
        for name in ("compact", "simple", "combined", "painter"):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as tmp:
                dest = Path(tmp) / "gpui renderer"
                subprocess.run([sys.executable, ROOT / "scripts/prepare-gpui.py",
                                "--offline", "--variant", name, dest], check=True)
                atlas = (dest / "src/wgpu_atlas.rs").read_text()
                shader = (dest / "src/shaders.wgsl").read_text()
                renderer = (dest / "src/wgpu_renderer.rs").read_text()
                self.assertEqual("start small mask atlases" in atlas, name in ("compact", "combined"))
                self.assertEqual("fs_plain_sprite" in shader, name in ("simple", "combined"))
                self.assertEqual("pipelines.plain_sprites" in renderer, name in ("simple", "combined"))
                self.assertEqual("ensure_depth_texture" in renderer, name != "painter")
                self.assertEqual("vs_opaque_quad" in shader, name != "painter")
                self.assertEqual("is_opaque_rectangle" in shader, name != "painter")
                self.assertNotIn("self.storage.spare", atlas)
                self.assertEqual((dest / "LICENSE-APACHE").read_bytes(),
                                 (ROOT / "patches/LICENSE-APACHE").read_bytes())

    def test_build_config_and_overwrite_protection(self):
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "renderer with spaces"
            command = [sys.executable, ROOT / "scripts/prepare-gpui.py", "--offline", dest]
            subprocess.run(command, check=True)
            config = tomllib.loads((dest / "gpui-av.toml").read_text())
            self.assertEqual(config["patch"]["crates-io"]["gpui-pre-wgpu"]["path"], str(dest.resolve()))
            self.assertEqual((dest / "LICENSE-APACHE").read_bytes(), (ROOT / "patches/LICENSE-APACHE").read_bytes())
            source = dest / "src/wgpu_atlas.rs"
            self.assertIn("Modified by gpui-av", source.read_text())
            source.write_text("user edit")
            result = subprocess.run(command, capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(source.read_text(), "user edit")


if __name__ == "__main__":
    unittest.main()

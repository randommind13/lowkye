"""Verify stale builds cannot pass the deployment gate; uses disposable Git only."""
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('release_gate', Path(__file__).with_name('release_gate.py'))
gate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gate)


class ReleaseGateTests(unittest.TestCase):
    def test_non_main_cannot_deploy(self):
        env = dict(os.environ, WORKERS_CI='1', WORKERS_CI_BRANCH='chore/test')
        result = subprocess.run(['bash', str(gate.ROOT/'scripts/deploy-cloud.sh')],
                                env=env, capture_output=True, text=True)
        self.assertEqual(result.returncode, 1)
        self.assertIn('branch must be main', result.stderr)

    def test_source_and_artifact_binding(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            def run(*args):
                return subprocess.run(['git', '-C', directory, *args], check=True, capture_output=True)
            run('init')
            run('config', 'user.name', 'Test')
            run('config', 'user.email', 'test@example.invalid')
            (root/'Cargo.toml').write_text('[workspace.package]\nversion="0.5.0-rc.1"\n')
            (root/'Cargo.lock').write_text('\n'.join(f'[[package]]\nname="{p}"\nversion="0.5.0-rc.1"' for p in ('lowkye','lowkye-core','lowkye-edge','lowkye-ui')))
            (root/'CHANGELOG.md').write_text('## 0.5.0-rc.1 — candidate\n')
            (root/'.gitignore').write_text('/target/\n/web/ui/\n/crates/edge/build/\n')
            run('add', '.')
            run('commit', '-m', 'Fixture')
            for name in ('web/ui/lowkye_ui_bg.wasm', 'crates/edge/build/index.js'):
                path = root/name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b'fixture')
            original = gate.snapshot(root)
            self.assertEqual(original, json.loads(json.dumps(original)))
            (root/'web/ui/lowkye_ui_bg.wasm').write_bytes(b'changed')
            self.assertNotEqual(original, gate.snapshot(root))
            (root/'CHANGELOG.md').write_text('edited')
            with self.assertRaises(ValueError):
                gate.snapshot(root)
            run('checkout', '--', 'CHANGELOG.md')
            (root/'new-source.rs').write_text('new source')
            with self.assertRaises(ValueError):
                gate.snapshot(root)
            (root/'new-source.rs').unlink()
            (root/'crates/edge/build/index.js').unlink()
            with self.assertRaises(ValueError):
                gate.snapshot(root)


if __name__ == '__main__':
    unittest.main()

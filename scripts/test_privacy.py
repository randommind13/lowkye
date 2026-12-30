import tempfile
import unittest
import zipfile
import hashlib
import json
import subprocess
from pathlib import Path
from privacy_check import private_path, scan
from source_release import build
from init_public_repo import checked_contents, initialize


class PrivacyChecks(unittest.TestCase):
    def test_private_paths_are_excluded(self):
        for p in ['.git/config', 'data/room.db', '.env', '.env.production', '.dev.vars',
                  '.wrangler/state/db', 'control.json', 'owner-link.txt', 'room.key',
                  'key.pem', '.openai/hosting.json', 'backup/copy.db', 'exports/chat.json',
                  'target/release/lowkye', 'wrangler.toml']:
            self.assertTrue(private_path(p), p)
        for p in ['Cargo.lock', '.env.example', '.openai/hosting.example.json',
                  'wrangler.toml.example', 'crates/core/src/lib.rs']:
            self.assertFalse(private_path(p), p)

    def test_patterns_report_labels_without_secret_values(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            # Construct disposable synthetic strings, never real deployment values.
            text = 'https://' + 'sample.account.' + 'chatgpt' + '.site/#key=' + 'A' * 43
            (root / 'sample.md').write_text(text)
            labels = {kind for _, kind in scan(root, ['sample.md'])}
            self.assertIn('account-bearing-host', labels)
            self.assertIn('live-capability-candidate', labels)
            self.assertNotIn(text, repr(labels))

    def test_host_repair_link_is_a_secret(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / 'sample.md').write_text('https://chat.example.com/host/pair/abc12345#repair=' + 'A' * 43)
            self.assertIn(('sample.md', 'live-capability-candidate'), scan(root, ['sample.md']))

    def test_source_archive_does_not_copy_private_files_or_history(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d) / 'source'
            root.mkdir()
            (root / 'README.md').write_text('Generic source')
            (root / '.env.example').write_text('CHAT_DOMAIN=chat.example.com\n')
            (root / '.env').write_text('PRIVATE_LOCAL_VALUE')
            (root / 'owner-link.txt').write_text('PRIVATE_LOCAL_VALUE')
            (root / 'data').mkdir()
            (root / 'data/room.db').write_text('PRIVATE_LOCAL_VALUE')
            out = Path(d) / 'release.zip'
            build(root, out)
            with zipfile.ZipFile(out) as z:
                self.assertIn('lowkye/README.md', z.namelist())
                self.assertIn('lowkye/SOURCE_MANIFEST.json', z.namelist())
                self.assertNotIn('lowkye/.env', z.namelist())
                self.assertNotIn('lowkye/owner-link.txt', z.namelist())
                self.assertFalse(any('data/' in n or '.git/' in n for n in z.namelist()))
                self.assertFalse(any(b'PRIVATE_LOCAL_VALUE' in z.read(n) for n in z.namelist()))

    def test_denied_personal_string_blocks_archive(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d) / 'source'
            root.mkdir()
            (root / 'README.md').write_text('Private sample identity')
            deny = Path(d) / 'deny'
            deny.write_text('Private sample identity\n')
            with self.assertRaises(ValueError):
                build(root, Path(d) / 'release.zip', deny)

    def test_symlinks_are_rejected(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / 'outside.txt').write_text('test')
            (root / 'alias').symlink_to(root / 'outside.txt')
            self.assertTrue(scan(root, ['alias']))

    def test_repack_regenerates_one_manifest(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d) / 'source'
            root.mkdir()
            (root / 'README.md').write_text('Generic source')
            (root / 'SOURCE_MANIFEST.json').write_text('{"old":true}')
            out = Path(d) / 'release.zip'
            build(root, out)
            with zipfile.ZipFile(out) as z:
                self.assertEqual(z.namelist().count('lowkye/SOURCE_MANIFEST.json'), 1)
                self.assertNotIn(b'"old":true', z.read('lowkye/SOURCE_MANIFEST.json'))

    def test_short_numeric_identity_does_not_match_sha256_checksum(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / 'manifest.json').write_text('"' + 'a' * 30 + '1234' + 'b' * 30 + '"')
            self.assertEqual(scan(root, ['manifest.json'], ['1234']), [])
            (root / 'README.md').write_text('https://account-1234.example')
            self.assertTrue(scan(root, ['README.md'], ['1234']))

    def test_archive_must_be_outside_source(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / 'README.md').write_text('text')
            with self.assertRaises(ValueError):
                build(root, root / 'release.zip')

    def test_cloud_hosts_and_generated_worker_files_are_private(self):
        for name in ['wrangler.json', 'crates/edge/build/index.js', 'web/ui/lowkye_ui.js', 'trace.log', 'copy.bundle']:
            self.assertTrue(private_path(name), name)
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / 'sample.md').write_text('https://' + 'test.account.' + 'workers' + '.dev/')
            self.assertIn(('sample.md', 'live-cloud-host'), scan(root, ['sample.md']))
            (root / 'sample.md').write_text('https://YOUR_WORKER.workers.dev')
            self.assertEqual(scan(root, ['sample.md']), [])

    def test_clean_repository_has_one_generic_commit_and_no_remote(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d) / 'source'
            root.mkdir()
            (root / 'README.md').write_text('Generic source')
            archive = Path(d) / 'source.zip'
            build(root, archive)
            dest = Path(d) / 'clean'
            initialize(archive, dest)
            def git(*args):
                return subprocess.check_output(['git', '-C', str(dest), *args], text=True).strip()
            self.assertEqual(git('rev-list', '--count', 'HEAD'), '1')
            self.assertEqual(git('show', '-s', '--format=%an|%ae|%cn|%ce'),
                             'Lowkye contributors|maintainers@example.invalid|Lowkye contributors|maintainers@example.invalid')
            self.assertEqual(git('remote'), '')
            with self.assertRaises(FileExistsError):
                initialize(archive, dest)

    def test_import_rejects_tampering_extra_files_and_path_traversal(self):
        with tempfile.TemporaryDirectory() as d:
            archive = Path(d) / 'source.zip'
            good = b'Generic source'
            manifest = {'format': 1, 'files': {'README.md': hashlib.sha256(good).hexdigest()}}
            for rel, raw in [('lowkye/README.md', b'changed'),
                             ('lowkye/extra.md', good), ('lowkye/../outside.md', good),
                             ('lowkye/.git/config', good)]:
                with zipfile.ZipFile(archive, 'w') as z:
                    z.writestr('lowkye/SOURCE_MANIFEST.json', json.dumps(manifest))
                    z.writestr(rel, raw)
                with self.assertRaises(ValueError):
                    checked_contents(archive)


if __name__ == '__main__':
    unittest.main()


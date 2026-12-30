#!/usr/bin/env python3
"""Create an offline source-review repository with one generic root commit.

This does not publish, add a remote, copy development history, or select a license.
"""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import stat
import subprocess
import zipfile

from privacy_check import private_path, scan


def checked_contents(archive_path):
    with zipfile.ZipFile(archive_path) as archive:
        infos = archive.infolist()
        if len(infos) > 500 or sum(i.file_size for i in infos) > 8 * 1024 * 1024:
            raise ValueError('Source archive exceeds review-package limits')
        contents = {}
        for item in infos:
            parts = PurePosixPath(item.filename).parts
            if (not parts or parts[0] != 'lowkye' or len(parts) < 2
                    or '..' in parts or '\\' in item.filename or ':' in item.filename
                    or item.filename.startswith('/') or item.is_dir()
                    or stat.S_ISLNK(item.external_attr >> 16)):
                raise ValueError('Unsafe source archive path or entry type')
            rel = '/'.join(parts[1:])
            if private_path(rel) or rel in contents:
                raise ValueError('Private or duplicate source archive path')
            contents[rel] = archive.read(item)
    if 'SOURCE_MANIFEST.json' not in contents:
        raise ValueError('Missing source manifest')
    manifest = json.loads(contents.pop('SOURCE_MANIFEST.json'))
    expected = manifest.get('files')
    if manifest.get('format') != 1 or not isinstance(expected, dict):
        raise ValueError('Unsupported source manifest')
    if set(contents) != set(expected):
        raise ValueError('Manifest file set does not match the archive')
    for rel, raw in contents.items():
        if hashlib.sha256(raw).hexdigest() != expected[rel]:
            raise ValueError('Source manifest hash mismatch')
        raw.decode('utf-8')
    return contents, manifest


def initialize(archive_path, destination):
    contents, manifest = checked_contents(archive_path)
    destination = destination.resolve()
    # Never merge into an existing directory, even an empty one.
    destination.mkdir(parents=True, exist_ok=False)
    for rel, raw in contents.items():
        target = destination / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(raw)
    (destination / 'SOURCE_MANIFEST.json').write_text(json.dumps(manifest, indent=2) + '\n')
    findings = scan(destination, list(contents) + ['SOURCE_MANIFEST.json'])
    if findings:
        raise ValueError('Extracted source failed the privacy check')
    env = os.environ.copy()
    for name in list(env):
        if name.startswith('GIT_'):
            del env[name]
    stamp = datetime.now(timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')
    env.update(GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL=os.devnull,
               GIT_AUTHOR_NAME='Lowkye contributors',
               GIT_AUTHOR_EMAIL='maintainers@example.invalid',
               GIT_COMMITTER_NAME='Lowkye contributors',
               GIT_COMMITTER_EMAIL='maintainers@example.invalid',
               GIT_AUTHOR_DATE=stamp, GIT_COMMITTER_DATE=stamp)
    def git(*args):
        return subprocess.run(['git', '-C', str(destination),
                               '-c', 'core.hooksPath=' + os.devnull,
                               '-c', 'commit.gpgsign=false', *args],
                              env=env, check=True, capture_output=True, text=True)
    git('-c', 'init.templateDir=', 'init', '--initial-branch=main')
    git('config', 'user.name', 'Lowkye contributors')
    git('config', 'user.email', 'maintainers@example.invalid')
    git('add', '--all')
    git('commit', '--no-gpg-sign', '-m', 'Initial source review')
    if git('rev-list', '--count', 'HEAD').stdout.strip() != '1':
        raise ValueError('Expected exactly one source commit')
    if git('remote').stdout.strip():
        raise ValueError('Review repository must not have a remote')
    return len(contents)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--archive', type=Path, required=True)
    parser.add_argument('--destination', type=Path, required=True)
    args = parser.parse_args()
    count = initialize(args.archive, args.destination)
    print(f'Created review repository: {count} source files, one root commit, no remote.')
    print('Verify the included license and review the package before public publication.')


if __name__ == '__main__':
    main()

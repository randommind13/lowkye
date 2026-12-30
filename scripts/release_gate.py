#!/usr/bin/env python3
"""Bind a successful checked cloud build to its source and generated artifacts."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
STAMP = Path('target/cloud-release-gate.json')


def git(root, *args):
    return subprocess.check_output(['git', '-C', str(root), *args]).decode().strip()


def digest(root, paths):
    result = hashlib.sha256()
    for name in sorted(paths):
        file = root / name
        if not file.is_file() or file.is_symlink():
            raise ValueError('Missing or unsupported release input: ' + name)
        result.update(name.encode() + b'\0' + hashlib.sha256(file.read_bytes()).digest())
    return result.hexdigest()


def snapshot(root):
    version = tomllib.loads((root / 'Cargo.toml').read_text())['workspace']['package']['version']
    if not re.fullmatch(r'\d+\.\d+\.\d+(?:-rc\.\d+)?', version):
        raise ValueError('Use an explicit stable or rc package version')
    if f'## {version} ' not in (root / 'CHANGELOG.md').read_text():
        raise ValueError('Version is missing from CHANGELOG.md')
    lock = tomllib.loads((root / 'Cargo.lock').read_text())
    local = [p for p in lock['package'] if p['name'] in ('lowkye', 'lowkye-core', 'lowkye-edge', 'lowkye-ui')]
    if len(local) != 4 or any(p['version'] != version for p in local):
        raise ValueError('Workspace versions do not match Cargo.lock')
    if git(root, 'status', '--porcelain', '--untracked-files=normal'):
        raise ValueError('Release checkout must be clean, including untracked source')
    files = git(root, 'ls-files', '-z').rstrip('\0').split('\0')
    artifacts = [p.relative_to(root).as_posix() for base in ('crates/edge/build', 'web/ui')
                 for p in (root / base).rglob('*') if p.is_file()]
    if not (root / 'crates/edge/build/index.js').is_file() or not (root / 'web/ui/lowkye_ui_bg.wasm').is_file():
        raise ValueError('Cloud or UI build is missing')
    return {'format': 1, 'version': version, 'commit': git(root, 'rev-parse', 'HEAD'),
            'source_sha256': digest(root, files), 'artifacts_sha256': digest(root, artifacts)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('clear', 'seal', 'verify'))
    args = parser.parse_args()
    marker = ROOT / STAMP
    if args.action == 'clear':
        marker.unlink(missing_ok=True)
        return
    current = snapshot(ROOT)
    if args.action == 'seal':
        marker.parent.mkdir(parents=True, exist_ok=True)
        marker.write_text(json.dumps(current, sort_keys=True) + '\n')
    elif json.loads(marker.read_text()) != current:
        raise ValueError('Source or artifacts changed after checked build; rebuild')
    print(f"Release gate {args.action}: {current['version']} {current['commit'][:12]}")


if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print('Release gate failed: ' + str(error), file=sys.stderr)
        sys.exit(1)

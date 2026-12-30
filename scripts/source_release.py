#!/usr/bin/env python3
"""Package a source-only ZIP without Git history, data, deployment identity or credentials."""
import argparse
import hashlib
import json
import tempfile
import zipfile
from pathlib import Path
from privacy_check import private_path, scan, source_paths


def build(root, output, deny_file=None):
    root = root.resolve()
    output = output.resolve()
    if output == root or root in output.parents:
        raise ValueError('Write the archive OUTSIDE the source directory')
    selected = [p for p in source_paths(root) if not private_path(p) and p != 'SOURCE_MANIFEST.json']
    deny = deny_file.read_text().splitlines() if deny_file else []
    findings = scan(root, selected, deny)
    if findings:
        raise ValueError('Privacy scan failed: ' + ', '.join(f'{p}:{label}' for p, label in findings))
    output.parent.mkdir(parents=True, exist_ok=True)
    contents = {p: (root / p).read_bytes() for p in selected}
    manifest = {'format': 1, 'scope': 'source-only; no Git history or live configuration',
                'files': {p: hashlib.sha256(raw).hexdigest() for p, raw in contents.items()}}
    with tempfile.NamedTemporaryFile(dir=output.parent, suffix='.tmp', delete=False) as tmp:
        staged = Path(tmp.name)
    try:
        with zipfile.ZipFile(staged, 'w', zipfile.ZIP_DEFLATED) as archive:
            for rel, raw in contents.items():
                item = zipfile.ZipInfo('lowkye/' + rel, date_time=(1980, 1, 1, 0, 0, 0))
                item.compress_type = zipfile.ZIP_DEFLATED
                item.external_attr = 0o100644 << 16
                archive.writestr(item, raw)
            metadata = zipfile.ZipInfo('lowkye/SOURCE_MANIFEST.json', date_time=(1980, 1, 1, 0, 0, 0))
            metadata.compress_type = zipfile.ZIP_DEFLATED
            metadata.external_attr = 0o100644 << 16
            archive.writestr(metadata, json.dumps(manifest, indent=2) + '\n')
        with zipfile.ZipFile(staged) as archive:
            if any(private_path(p.removeprefix('lowkye/')) for p in archive.namelist()):
                raise ValueError('Private file in source archive')
            for rel, digest in manifest['files'].items():
                if hashlib.sha256(archive.read('lowkye/' + rel)).hexdigest() != digest:
                    raise ValueError('Source manifest verification failed')
        staged.replace(output)
    finally:
        staged.unlink(missing_ok=True)
    return len(selected)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=Path.cwd())
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--deny-file', type=Path)
    args = parser.parse_args()
    count = build(args.root, args.output, args.deny_file)
    print(f'Packaged {count} source files plus integrity manifest; no Git history included.')


if __name__ == '__main__':
    main()


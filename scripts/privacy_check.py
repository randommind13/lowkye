#!/usr/bin/env python3
"""Local source-release checks. No network calls; never prints matched secret values."""
import argparse
import fnmatch
import os
import re
import subprocess
from pathlib import Path

PRIVATE_DIRS = {'.git', 'target', 'dist', 'outputs', 'data', '.wrangler',
                'node_modules', '__pycache__', 'backup', 'backups', 'exports'}
PRIVATE_GLOBS = ('*.db', '*.db-wal', '*.db-shm', '*.sqlite', '*.sqlite3',
                 '*.sqlite-wal', '*.sqlite-shm', '*.key', '*.pem', '*.p12', '*.pfx',
                 'owner-link*.txt', 'chat-export*.json', '*.new', '*.log',
                 '*.zip', '*.tar', '*.gz', '*.bundle', '*.keystore', '*.p8')
PRIVATE_NAMES = {'control.json', 'reset.pending', '.lock', '.privacy-deny',
                 'wrangler.toml', 'wrangler.json', '.dev.vars'}
PATTERNS = {
    'account-bearing-host': re.compile(r'https?://[^\s\x22\x27<>`]*\.chatgpt\.site', re.I),
    'live-cloud-host': re.compile(r'https?://(?!YOUR_WORKER\.workers\.dev(?:[/\s\x22\x27<>`]|$))[^\s\x22\x27<>`/]+\.(?:workers\.dev|pages\.dev)', re.I),
    'deployment-id': re.compile(r'appg(?:prj|repo|ver|dep)_[A-Za-z0-9_-]{12,}'),
    'live-capability-candidate': re.compile(r'https?://[^\s\x22\x27<>`]+#(?:key|k|invite|setup|repair)=[A-Za-z0-9_-]{32,}'),
    'api-token-candidate': re.compile(r'\b(?:AKIA[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|art_v2_[A-Za-z0-9_-]{20,})\b'),
    'private-key-candidate': re.compile(r'-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----'),
}

def private_path(rel):
    p = Path(rel)
    if any(part in PRIVATE_DIRS for part in p.parts):
        return True
    if rel == '.openai/hosting.json' or rel.startswith(('crates/edge/build/', 'web/ui/')) or p.name in PRIVATE_NAMES:
        return True
    if p.name.startswith('.env') and p.name != '.env.example':
        return True
    if p.name.startswith('.dev.vars.') and p.name != '.dev.vars.example':
        return True
    return any(fnmatch.fnmatch(p.name, pattern) for pattern in PRIVATE_GLOBS)


def source_paths(root):
    """Tracked source when in a repo; otherwise a pruned plain source directory."""
    if (root / '.git').exists():
        result = subprocess.run(['git', '-C', str(root), 'ls-files', '-z'],
                                check=True, capture_output=True)
        return sorted(p for p in result.stdout.decode().split('\0') if p)
    files = []
    for folder, dirs, names in os.walk(root):
        dirs[:] = sorted(d for d in dirs if d not in PRIVATE_DIRS)
        for name in names:
            files.append((Path(folder) / name).relative_to(root).as_posix())
    return sorted(files)


def scan(root, paths, deny_words=()):
    findings = []
    for rel in paths:
        path = root / rel
        if private_path(rel):
            findings.append((rel, 'private-or-generated-path'))
            continue
        if path.is_symlink():
            findings.append((rel, 'symlink-not-allowed-in-source-release'))
            continue
        try:
            text = path.read_text(encoding='utf-8')
        except UnicodeDecodeError:
            findings.append((rel, 'binary-not-allowed-in-source-release'))
            continue
        for label, pattern in PATTERNS.items():
            if pattern.search(text):
                findings.append((rel, label))
        if any(word.casefold() in rel.casefold() for word in deny_words if word):
            findings.append((rel, 'private-deny-list-path-match'))
        # Hex SHA-256 checksums are integrity data, not a person's short numeric suffix.
        # Secret/capability regexes above still inspect the original, unmodified text.
        folded = re.sub(r'\b[0-9a-fA-F]{64}\b', '', text).casefold()
        if any(word.casefold() in folded for word in deny_words if word):
            findings.append((rel, 'private-deny-list-match'))
    return findings


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=Path.cwd())
    parser.add_argument('--distribution', action='store_true',
                        help='Inspect every file in an extracted source distribution, including private directories')
    parser.add_argument('--deny-file', type=Path,
                        help='Private local file of personal strings; never commit this file')
    args = parser.parse_args()
    root = args.root.resolve()
    deny = args.deny_file.read_text().splitlines() if args.deny_file else []
    if args.distribution:
        paths = sorted(p.relative_to(root).as_posix() for p in root.rglob('*')
                       if p.is_file() or p.is_symlink())
    else:
        paths = source_paths(root)
    findings = scan(root, paths, deny)
    for rel, label in findings:
        print(f'FAIL {label}: {rel}')
    print(f'Checked {len(paths)} source files; findings: {len(findings)}')
    return 1 if findings else 0


if __name__ == '__main__':
    raise SystemExit(main())


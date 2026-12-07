#!/usr/bin/env python3
"""Apply the reviewed companion patch to a dedicated, pinned OpenIDEA checkout."""
import argparse
from pathlib import Path
import shutil
import subprocess

BASE = 'df1af844087375e459b6cfb366c10e3e76ee990c'
ROOT = Path(__file__).resolve().parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('checkout', type=Path)
parser.add_argument('--check', action='store_true', help='verify an already prepared checkout without writing')
args = parser.parse_args()
checkout = args.checkout.resolve(strict=True)
def git(*arguments, check=True):
    return subprocess.run(['git', '-C', str(checkout), *arguments], check=check, capture_output=True, text=True)
if git('rev-parse', 'HEAD').stdout.strip() != BASE:
    raise SystemExit('The checkout is not the pinned OpenIDEA v0.1.58 commit; nothing changed.')
patch = ROOT / 'openidea-v0.1.58.patch'
files = [(source, checkout / source.relative_to(ROOT / 'openidea')) for source in sorted((ROOT / 'openidea').rglob('*')) if source.is_file()]
if args.check:
    if git('apply', '--reverse', '--check', str(patch), check=False).returncode:
        raise SystemExit('Companion patch is absent or differs from this source version.')
    for source, target in files:
        if target.is_symlink() or not target.is_file() or target.read_bytes() != source.read_bytes():
            raise SystemExit(f'Companion file differs: {target.relative_to(checkout)}')
    print('PASS: pinned host, companion patch and overlay files match')
else:
    if git('status', '--porcelain', '--untracked-files=all').stdout:
        raise SystemExit('Use a clean dedicated checkout; existing work is not overwritten. Use --check for an already prepared checkout.')
    for source, target in files:
        if target.exists() or target.is_symlink():
            raise SystemExit(f'Overlay target already exists: {target.relative_to(checkout)}')
    git('apply', '--check', str(patch))
    git('apply', str(patch))
    for source, target in files:
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
    print('Prepared companion source; build it using host/README.md')

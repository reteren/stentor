"""Builds the installer: python installer/build.py  (after cargo build --release -p stentor-gpui)

Reads the version from Cargo.toml, draws the pictures with art.py and runs makensis.
"""
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
CREDIT = 'dreamloader - melodie'


def makensis():
    found = shutil.which('makensis')
    if found:
        return found
    for folder in (Path(os.environ.get('LOCALAPPDATA', '')) / 'tauri/NSIS', Path(os.environ.get('ProgramFiles(x86)', '')) / 'NSIS'):
        if (folder / 'makensis.exe').exists():
            return str(folder / 'makensis.exe')
    sys.exit('makensis not found: install NSIS 3')


def main():
    version = re.search(r'^version = "(.+)"', (ROOT / 'Cargo.toml').read_text(encoding='utf-8'), re.M).group(1)
    if not (ROOT / 'target/release/stentor.exe').exists():
        sys.exit('build the program first: cargo build --release -p stentor-gpui')
    subprocess.run([sys.executable, str(HERE / 'art.py'), str(HERE / 'build/art'), version, CREDIT], check=True)
    (ROOT / 'release').mkdir(exist_ok=True)
    subprocess.run([makensis(), '/V2', f'/DVERSION={version}', str(HERE / 'stentor.nsi')], check=True)
    print(ROOT / f'release/Stentor_{version}_x64-setup.exe')


if __name__ == '__main__':
    main()

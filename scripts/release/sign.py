"""Signs a release's zip, so that players' programs install it: python scripts/release/sign.py <DragonBallFusions-...-windows-x64.zip>

DBFusions-Studio's zips too. Writes <zip>.sig beside it, to upload with the zip. Asks for the key's passphrase in this window; the key itself is only read by ssh-keygen.
The key's place is FUSIONS_SIGNING_KEY in local_settings.txt (or the environment). docs/releasing.md says how to make one.
"""
import hashlib
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

PORT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(PORT))
import port_paths  # noqa: E402

KEYS = PORT / 'runtime/update_keys.txt'
PURPOSE = 'dbfusions-update'        # as in runtime/update_signature.rs
PROGRAMS = ('DragonBallFusions', 'DBFusions-Studio')        # Product::name in runtime/updater.rs and in the Studio's updater.rs


def ssh_keygen():
    """Windows' own: the one that comes with an old Git can't sign files."""
    own = Path(os.environ.get('SystemRoot', '')) / 'System32/OpenSSH/ssh-keygen.exe'
    return str(own) if own.is_file() else 'ssh-keygen'


def message(version, data, program=PROGRAMS[0]):
    return f'{program} {version} {hashlib.sha256(data).hexdigest()}\n'.encode()


def verify(zip_file, version, signature_file, keys=KEYS, program=PROGRAMS[0]):
    """'' when the signature is right and by one of the keys the programs have, or what is wrong."""
    lines = [line for line in keys.read_text(encoding='utf-8').splitlines() if line.strip() and not line.startswith('#')]
    if not lines:
        return f'{keys.name} has no key'
    with tempfile.TemporaryDirectory() as folder:
        allowed = Path(folder) / 'allowed'
        allowed.write_text(''.join(f'releases {" ".join(line.split()[:2])}\n' for line in lines), encoding='ascii', newline='\n')
        done = subprocess.run([ssh_keygen(), '-Y', 'verify', '-f', str(allowed), '-I', 'releases', '-n', PURPOSE, '-s', str(signature_file)],
                              input=message(version, zip_file.read_bytes(), program), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
    return '' if done.returncode == 0 else done.stdout.decode('utf-8', 'replace').strip() or 'the signature is wrong'


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    zip_file = Path(sys.argv[1])
    named = re.fullmatch(rf'({"|".join(PROGRAMS)})-(.+)-windows-x64\.zip', zip_file.name)
    if not named or not zip_file.is_file():
        sys.exit(f'sign.py: {zip_file} is no release zip')
    key = Path(str(port_paths.setting('FUSIONS_SIGNING_KEY', '')))
    if not key.is_file():
        sys.exit('sign.py: FUSIONS_SIGNING_KEY in local_settings.txt does not name a key. docs/releasing.md says how to make one')
    signature = zip_file.with_name(zip_file.name + '.sig')
    with tempfile.TemporaryDirectory() as folder:
        text = Path(folder) / 'message'
        text.write_bytes(message(named[2], zip_file.read_bytes(), named[1]))
        # not hidden: it asks for the passphrase here
        if subprocess.run([ssh_keygen(), '-Y', 'sign', '-f', str(key), '-n', PURPOSE, str(text)]).returncode:
            sys.exit('sign.py: ssh-keygen did not sign it')
        signature.write_bytes(text.with_name('message.sig').read_bytes())
    if wrong := verify(zip_file, named[2], signature, program=named[1]):
        signature.unlink()
        sys.exit(f'sign.py: players would not take it: {wrong}. Is the public key in {KEYS.relative_to(PORT)}?')
    print(f'{signature}: upload it with the zip')


if __name__ == '__main__':
    main()

"""Change only Ravenswatch's own empty LaunchOptions in a closed Steam client."""
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

GAME = ('userlocalconfigstore', 'software', 'valve', 'steam', 'apps', '2071280')
TOKEN = re.compile(r'\s+|//[^\n]*|"(?:[^"\\]|\\.)*"|[{}]')


def edit(text, command, remove=False):
    """Return original for an idempotent install, None for manual setup."""
    stack = []
    key = None
    target = end = None
    seen = False
    pos = 0
    while pos < len(text):
        token = TOKEN.match(text, pos)
        if not token:
            return None
        pos = token.end()
        value = token.group()
        if value.isspace() or value.startswith('//'):
            continue
        if value == '{':
            if key is None:
                return None
            stack.append(key)
            key = None
            if tuple(stack) == GAME:
                if seen:
                    return None
                seen = True
        elif value == '}':
            if key is not None or not stack:
                return None
            if tuple(stack) == GAME:
                end = token.start()
            stack.pop()
        elif key is None:
            key = value[1:-1].lower()
        else:
            if tuple(stack) == GAME and key == 'launchoptions':
                if target is not None:
                    return None
                target = token
            key = None
    if key is not None or stack or end is None:
        return None
    encoded = json.dumps(command, ensure_ascii=False)
    if target:
        if target.group() == encoded:
            return text[:target.start()] + '""' + text[target.end():] if remove else text
        if target.group() != '""':
            return None
        return text if remove else text[:target.start()] + encoded + text[target.end():]
    if remove:
        return text
    start = text.rfind('\n', 0, end) + 1
    indent = text[start:end]
    if indent.strip():
        return None
    newline = '\r\n' if '\r\n' in text else '\n'
    return text[:start] + indent + '\t"LaunchOptions"\t\t' + encoded + newline + text[start:]


def stopped():
    return subprocess.run(['pgrep', '-u', str(os.getuid()), '-x', 'steam'],
                          stdout=subprocess.DEVNULL).returncode == 1


def configure(config, command, close_prompt, remove=False):
    file = Path(config) / 'localconfig.vdf'
    if file.is_symlink() or not file.is_file():
        return False
    def read():
        with file.open(encoding='utf-8', newline='') as stream:
            return stream.read()
    original = read()
    updated = edit(original, command, remove)
    if updated is None or original == updated:
        return original == updated
    if not stopped():
        if not close_prompt() or not stopped():
            return False
        # Steam rewrites the file during exit.
        original = read()
        updated = edit(original, command, remove)
        if updated is None:
            return False
    with tempfile.TemporaryDirectory(dir=file.parent) as temp:
        staged = Path(temp) / file.name
        staged.write_bytes(updated.encode())
        staged.chmod(file.stat().st_mode & 0o777)
        if file.is_symlink() or not stopped() or read() != original:
            return False
        staged.replace(file)
    return True

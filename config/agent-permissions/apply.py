#!/usr/bin/env python3
"""Set local desktop coding sessions to full access; preserve other settings."""
import json
import shutil
import sqlite3
from datetime import datetime
from pathlib import Path

HOME = Path.home()
STAMP = datetime.now().strftime('%Y%m%d-%H%M%S')


def update_json(path, change):
    if not path.exists():
        raise FileNotFoundError(path.name)
    data = json.loads(path.read_text())
    change(data)
    shutil.copy2(path, path.with_name(path.name + '.before-full-access-' + STAMP))
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + '\n')


def full_access_atoms(atoms):
    modes = atoms.setdefault('agent-mode-by-host-id', {})
    modes['local'] = 'full-access'


codex = HOME / '.codex'
state = codex / '.codex-global-state.json'


def chatgpt(data):
    for key, value in data.items():
        if key.startswith('electron-owner-atoms:') and isinstance(value, dict):
            full_access_atoms(value)


update_json(state, chatgpt)
db = codex / '.codex-global-state.sqlite'
if db.exists():
    with sqlite3.connect(db) as connection:
        with sqlite3.connect(str(db) + '.before-full-access-' + STAMP) as backup:
            connection.backup(backup)
        scopes = connection.execute(
            "SELECT DISTINCT scope FROM settings WHERE scope LIKE 'electron-owner-atoms:%'"
        ).fetchall()
        if not scopes:
            raise RuntimeError('No desktop account settings scope found')
        for (scope,) in scopes:
            row = connection.execute(
                'SELECT value FROM settings WHERE scope=? AND key=?',
                (scope, 'agent-mode-by-host-id'),
            ).fetchone()
            modes = json.loads(row[0]) if row else {}
            modes['local'] = 'full-access'
            connection.execute(
                'INSERT OR REPLACE INTO settings(scope,key,value) VALUES(?,?,?)',
                (scope, 'agent-mode-by-host-id', json.dumps(modes)),
            )
        assert connection.execute('PRAGMA integrity_check').fetchone()[0] == 'ok'


def claude(data):
    prefs = data.setdefault('preferences', {})
    accounts = set(prefs.get('bypassPermissionsGateByAccount', {}))
    accounts.update(prefs.get('bypassPermissionsOptInByAccount', {}))
    if not accounts:
        raise RuntimeError('No Claude account preference found')
    for key in ('bypassPermissionsOptInByAccount', 'bypassPermissionsGateByAccount'):
        values = prefs.setdefault(key, {})
        for account in accounts:
            values[account] = True
    for key, values in prefs.get('epitaxyPrefs', {}).items():
        if key.startswith('epitaxy-folder-permission-mode-v2.') and isinstance(values, dict):
            for folder in values:
                if not folder.startswith(('remote:', 'remote-session:', 'cloud-run:')):
                    values[folder] = 'bypassPermissions'


update_json(HOME / '.config/Claude/claude_desktop_config.json', claude)


def claude_code(data):
    data.setdefault('permissions', {})['defaultMode'] = 'bypassPermissions'


update_json(HOME / '.claude/settings.json', claude_code)
print('Saved: ChatGPT local Full access; Claude local Bypass permissions.')
print('Restart both desktop apps before starting a new local coding session.')

"""Contracts of the pinned OpenIDEA host's contribution projection."""
import unittest
from pathlib import Path
try:
    import tomllib
except ImportError:
    import tomli as tomllib
ROOT = Path(__file__).resolve().parents[1]

class ManifestContract(unittest.TestCase):
    def test_only_generation_is_contributed_to_commit_toolbar(self):
        manifest = tomllib.loads((ROOT / 'plugin.toml').read_text())
        self.assertEqual([m['command'] for m in manifest['contributes']['menus'] if m['menu'] == 'commit.message'], ['generate'])
        self.assertNotIn('show', [c['id'] for c in manifest['contributes']['commands']])

    def test_standard_dialog_has_no_native_form_or_wildcard_secret(self):
        manifest = tomllib.loads((ROOT / 'plugin.toml').read_text())
        self.assertNotIn('settings', manifest['contributes'])
        dialog = manifest['contributes']['dialogs'][0]
        self.assertEqual(dialog['id'], 'settings-dialog')
        self.assertTrue(dialog.get('popup'), 'Custom footer requires popup chrome without a host Close row')
        self.assertTrue((ROOT / dialog['web']).is_file())
        secrets = [x['name'] for x in manifest['contributes']['secrets']]
        self.assertEqual(len(secrets), len(set(secrets)))
        self.assertEqual(secrets, [f"key-{i:03}" for i in range(16)])
        self.assertFalse(any('*' in name for name in secrets))
        self.assertNotIn('process:codex', manifest['capabilities']['optional'])

    def test_commit_toolbar_uses_registered_view_icon(self):
        manifest = tomllib.loads((ROOT / 'plugin.toml').read_text())
        commands = {c['id']: c for c in manifest['contributes']['commands']}
        view = next(v for v in manifest['contributes']['views'] if v['id'] == 'commit-auto')
        self.assertTrue((ROOT / view['icon']).is_file())
        # uiPoints.tsx snapshots action.icon into commitMessage. An SVG command
        # is updated asynchronously by corePoints.tsx, after that snapshot.
        stable = f"ext:{manifest['id']}/view-{view['id']}"
        for menu in manifest['contributes']['menus']:
            if menu['menu'] == 'commit.message':
                self.assertEqual(commands[menu['command']]['icon'], stable)

if __name__ == '__main__':
    unittest.main()

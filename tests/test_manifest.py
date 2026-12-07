"""Contracts of the pinned OpenIDEA host's contribution projection."""
import unittest
from pathlib import Path
try:
    import tomllib
except ImportError:
    import tomli as tomllib
ROOT = Path(__file__).resolve().parents[1]

class ManifestContract(unittest.TestCase):
    def test_commit_toolbar_uses_registered_view_icon(self):
        manifest = tomllib.loads((ROOT / 'plugin.toml').read_text())
        commands = {c['id']: c for c in manifest['contributes']['commands']}
        view = next(v for v in manifest['contributes']['views'] if v['id'] == 'commit-tool')
        self.assertTrue((ROOT / view['icon']).is_file())
        # uiPoints.tsx snapshots action.icon into commitMessage. An SVG command
        # is updated asynchronously by corePoints.tsx, after that snapshot.
        stable = f"ext:{manifest['id']}/view-{view['id']}"
        for menu in manifest['contributes']['menus']:
            if menu['menu'] == 'commit.message':
                self.assertEqual(commands[menu['command']]['icon'], stable)

if __name__ == '__main__':
    unittest.main()

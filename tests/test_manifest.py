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

    def test_settings_has_one_current_entry_and_keeps_existing_keys(self):
        import json
        manifest = tomllib.loads((ROOT / 'plugin.toml').read_text())
        settings = manifest['contributes']['settings']
        self.assertEqual(settings['title'], 'Git Commit Auto')
        self.assertFalse(settings.get('pages'))
        self.assertEqual(settings['schema'], 'settings.schema.json')
        properties = json.loads((ROOT / settings['schema']).read_text())['properties']
        self.assertIn('language', properties)
        self.assertIn('customPrompt', properties)
        self.assertIn('customEndpoint', properties)
        self.assertEqual(properties['configuration']['default'], 'api')
        self.assertNotIn('enumOptions', properties['configuration'])
        self.assertNotIn('codexModel', properties)
        self.assertNotIn('process:codex', manifest['capabilities']['optional'])
        for provider in ['openai', 'deepseek', 'qwen', 'custom']:
            self.assertEqual(properties[provider + 'Endpoint']['default'], '')
            self.assertEqual(properties[provider + 'Model']['default'], '')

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

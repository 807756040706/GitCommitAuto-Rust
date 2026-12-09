"""Parse actual UI and browser test scripts before producing a distributable."""
import json
from pathlib import Path
import re
import shutil
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[1]


class UiSyntax(unittest.TestCase):
    def test_inline_scripts_parse(self):
        node = shutil.which('node')
        self.assertIsNotNone(node, 'Node.js is required to validate plugin UI scripts')
        files = sorted((ROOT / 'ui').glob('*.html')) + sorted((ROOT / 'tests').glob('*.html'))
        scripts = []
        for path in files:
            blocks = re.findall(r'<script(?:\s[^>]*)?>(.*?)</script>', path.read_text(), re.S | re.I)
            self.assertTrue(blocks, f'No inline script checked in {path.name}')
            scripts.extend({'name': str(path.relative_to(ROOT)), 'code': block} for block in blocks)
        result = subprocess.run(
            [node, '-e', "const vm=require('node:vm');const fs=require('node:fs');"
             "for(const s of JSON.parse(fs.readFileSync(0,'utf8'))) new vm.Script(s.code,{filename:s.name});"],
            input=json.dumps(scripts), text=True, capture_output=True, check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)

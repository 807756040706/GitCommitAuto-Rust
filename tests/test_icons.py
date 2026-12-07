"""Keep the small-size icon vector-native and shared by every rendered entry."""
from pathlib import Path
import unittest
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]

class IconContract(unittest.TestCase):
    def test_icon_is_compact_geometry_not_pixel_trace(self):
        data = (ROOT / 'assets/icons/commit-tool-vector.svg').read_bytes()
        root = ET.fromstring(data)
        ns = {'s': 'http://www.w3.org/2000/svg'}
        self.assertLessEqual(len(data), 16 * 1024)
        self.assertFalse(root.findall('.//s:image', ns))
        paths = root.findall('.//s:path', ns)
        self.assertTrue(paths)
        self.assertLess(len(paths), 20, 'Do not trace a tiny bitmap into hundreds of pixel paths')
        self.assertTrue(any('Q' in p.get('d', '') or 'C' in p.get('d', '') for p in paths))

    def test_html_uses_canonical_vector(self):
        source = (ROOT / 'src/ui.rs').read_text()
        self.assertIn('include_str!("../assets/icons/commit-tool-vector.svg")', source)
        self.assertNotIn('ai-toolbar.uri', source)
        html = (ROOT / 'ui/panel.html').read_text()
        self.assertNotIn('src="__AI_ICON__"', html)
        self.assertIn('__AI_ICON__', html)

if __name__ == '__main__':
    unittest.main()

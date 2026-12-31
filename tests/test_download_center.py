import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location('downloads', ROOT / 'scripts/generate_download_center.py')
dc = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(dc)


class DownloadCenterTests(unittest.TestCase):
    def setUp(self):
        dc.ROOT = ROOT
        dc.THEME = json.loads((ROOT / 'assets/readme/theme.json').read_text(encoding='utf-8'))

    def test_permanent_latest_links_and_cards(self):
        files, block = dc.make_files()
        cards = [path for path in files if path.startswith('download/')]
        self.assertEqual(len(cards), 4)
        self.assertEqual(block.count('width="260"'), 4)
        for edition, key, platform, architecture, kind, fmt in dc.CARDS:
            path = next(name for name in cards if name.startswith(f'download/{edition}/generated-{key}-'))
            self.assertIn(f']({dc.latest(edition)})', block)
            self.assertIn(f'assets/readme/{path}', block)
            self.assertIn(fmt, files[path])
            self.assertIn('Get latest release', files[path])
            self.assertNotIn('MiB', files[path])
        for edition, repo in dc.REPOS.items():
            self.assertIn(f'https://github.com/{repo}/releases/latest', block)
        self.assertNotIn('/releases/tag/', block)
        self.assertNotIn('/releases/download/', block)
        self.assertNotIn('v1.0.3', block)
        self.assertIn('SHA256SUMS', block)
        self.assertIn('## Download / Скачать', block)
        self.assertIn('Stable builds only · Только стабильные сборки.', block)
        for value in (block, *files.values()):
            for broken in ('В·', 'вЂ', 'РЎР', 'Р”Р'):
                self.assertNotIn(broken, value)
        self.assertEqual(dc.make_files(), (files, block))

    def test_svg_valid_and_responsive(self):
        files, block = dc.make_files()
        for value in files.values():
            ET.fromstring(value)
            self.assertIn('feGaussianBlur', value)
            self.assertIn(dc.THEME['accent'], value)
        ns = {'svg': 'http://www.w3.org/2000/svg'}
        desktop = next(name for name in files if name.startswith('banner-') and not name.startswith('banner-mobile-'))
        mobile = next(name for name in files if name.startswith('banner-mobile-'))
        for name, viewbox in [(desktop, '0 0 1200 220'), (mobile, '0 0 600 210')]:
            node = ET.fromstring(files[name])
            self.assertEqual(node.attrib['viewBox'], viewbox)
            self.assertEqual([x.text for x in node.findall('.//svg:text', ns)], ['Pirate Cinema', 'Your library. Your cinema.'])
            self.assertTrue(node.findall('.//svg:path', ns))
            self.assertIn('mesh-copper', files[name])
            self.assertFalse(node.findall('.//svg:circle', ns))
        hero = block.split('## Download /')[0]
        self.assertNotIn('<a ', hero)
        self.assertIn(f'assets/readme/{desktop}', hero)
        self.assertIn(f'assets/readme/{mobile}', hero)
        self.assertEqual(sum(name.startswith('banner') for name in files), 2)

    def test_download_workflow_manual_only_and_no_release_dependency(self):
        workflow = (ROOT / '.github/workflows/update-download-center.yml').read_text(encoding='utf-8')
        self.assertIn('on:\n  workflow_dispatch:\n', workflow)
        for trigger in ('workflow_run:', 'repository_dispatch:', 'schedule:', '  release:', 'pull_request:'):
            self.assertNotIn(trigger, workflow)
        self.assertNotIn('test_download_center.py', (ROOT / '.github/workflows/release.yml').read_text(encoding='utf-8'))

    def test_readme_preserved_and_markers_validated(self):
        original = '# Pirate Cinema\n\nOriginal content\n'
        block = dc.START + '\nnew\n' + dc.END
        updated = dc.update_readme(original, block)
        self.assertEqual(dc.update_readme(updated, block), updated)
        self.assertTrue(updated.endswith('\nOriginal content\n'))
        for malformed in [dc.START, dc.END, dc.END + dc.START, dc.START + dc.START + dc.END]:
            with self.assertRaises(ValueError):
                dc.update_readme(malformed, block)

    def test_determinism_cleanup_and_exclusive_writer(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            shutil.copytree(ROOT / 'assets/readme', root / 'assets/readme')
            (root / 'README.md').write_text('# Pirate Cinema\n\nKeep this.\n')
            folder = root / 'assets/readme/download/desktop'
            folder.mkdir(parents=True, exist_ok=True)
            stale = folder / 'generated-obsolete.svg'
            stale.write_text('stale')
            manual = folder / 'manual.svg'
            manual.write_text('keep')
            cmd = [sys.executable, str(ROOT / 'scripts/generate_download_center.py'), '--root', str(root)]
            subprocess.run(cmd, check=True, capture_output=True)
            self.assertFalse(stale.exists())
            self.assertEqual(manual.read_text(), 'keep')
            snapshot = {p.relative_to(root): (p.read_bytes(), p.stat().st_mtime_ns) for p in root.rglob('*') if p.is_file()}
            subprocess.run(cmd, check=True, capture_output=True)
            self.assertEqual(snapshot, {p.relative_to(root): (p.read_bytes(), p.stat().st_mtime_ns) for p in root.rglob('*') if p.is_file()})
            (root / '.download-center.lock').touch()
            self.assertNotEqual(subprocess.run(cmd, capture_output=True).returncode, 0)
            self.assertEqual((root / 'README.md').read_bytes(), snapshot[Path('README.md')][0])

    def test_concurrent_processes_leave_complete_outputs(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            shutil.copytree(ROOT / 'assets/readme', root / 'assets/readme')
            (root / 'README.md').write_text('# Pirate Cinema\n\nKeep this.\n')
            cmd = [sys.executable, str(ROOT / 'scripts/generate_download_center.py'), '--root', str(root)]
            processes = [subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE) for _ in range(2)]
            results = [p.communicate(timeout=20) for p in processes]
            self.assertIn(0, [p.returncode for p in processes])
            for process, (_, stderr) in zip(processes, results):
                if process.returncode:
                    self.assertIn(b'Another generator is running', stderr)
            value = (root / 'README.md').read_text(encoding='utf-8')
            self.assertEqual(value.count(dc.START), 1)
            self.assertEqual(value.count(dc.END), 1)
            self.assertTrue(value.endswith('\nKeep this.\n'))
            for path in (root / 'assets/readme').rglob('*.svg'):
                ET.parse(path)


if __name__ == '__main__':
    unittest.main()

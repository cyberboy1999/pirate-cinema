import copy
import http.client
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import urllib.error
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location('downloads', ROOT / 'scripts/generate_download_center.py')
dc = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(dc)


def release(edition='desktop', tag='v1.0', names=None):
    repo = dc.REPOS[edition]
    names = names if names is not None else (['Cinema-win-x64.exe', 'Cinema-x86_64.AppImage'] if edition == 'desktop' else ['Cinema-arm32-arm64.apk'])
    return {'id': 42, 'tag_name': tag, 'name': tag, 'published_at': '2026-12-04T00:00:00Z', 'html_url': f'https://github.com/{repo}/releases/tag/{tag}', 'assets': [{'name': name, 'size': 10485760, 'download_count': 7, 'browser_download_url': f'https://github.com/{repo}/releases/download/{tag}/{name}'} for name in names]}


def data():
    return {k: dc.normalize_release(v, release(k)) for k, v in dc.REPOS.items()}


class DownloadCenterTests(unittest.TestCase):
    def setUp(self):
        dc.ROOT = ROOT
        dc.THEME = json.loads((ROOT / 'assets/readme/theme.json').read_text())

    def test_generated_readme_and_svg_preserve_unicode(self):
        files, block = dc.make_files(data())
        for expected in ('## Download / Скачать', 'Stable builds only · Только стабильные сборки.',
                         'Report a bug / Сообщить об ошибке', 'Documentation / Документация',
                         ' · [Source]', 'Pirate Cinema — Desktop'):
            self.assertIn(expected, block)
        card = next(value for path, value in files.items() if path.startswith('download/'))
        self.assertIn(' · ', card)
        self.assertIn('Windows  ·  Linux  ·  Android', files['banner.svg'])
        _, empty = dc.make_files({'desktop': {'release': None}})
        self.assertIn('Стабильного релиза пока нет.', empty)
        self.assertIn('Данные релиза временно недоступны.', empty)
        for value in (block, empty, *files.values()):
            for broken in ('В·', 'вЂ', 'РЎР', 'Р”Р'):
                self.assertNotIn(broken, value)

    def test_platform_formats_and_architectures(self):
        cases = [('Cinema-win-x64.exe', 'desktop', 'Windows', 'x64'), ('Cinema-linux-aarch64.deb', 'desktop', 'Linux', 'ARM64'), ('Cinema-arm32-arm64.apk', 'android', 'Android', 'ARM64 + ARMv7'), ('Cinema-universal.apk', 'android', 'Android', 'Universal'), ('Cinema-i686.rpm', 'desktop', 'Linux', 'x86'), ('Cinema.apk', 'android', 'Android', 'Not specified')]
        for name, edition, platform, architecture in cases:
            with self.subTest(name=name):
                result = dc.classify(name, edition)
                self.assertEqual((result['platform'], result['architecture']), (platform, architecture))
        self.assertEqual(dc.classify('Cinema-linux-armhf.tar.gz', 'desktop')['type'], 'Archive')
        self.assertEqual(dc.classify('Cinema-Web-Setup-win-x64.exe', 'desktop')['type'], 'Web installer')
        self.assertEqual(
            dc.classify('Pirate-Cinema-1.0.2-x86_64.flatpak', 'desktop'),
            {'platform': 'Linux', 'architecture': 'x64', 'type': 'Package', 'format': 'FLATPAK'},
        )

    def test_service_files_and_cross_platform_excluded(self):
        self.assertIsNone(dc.classify('Pirate-Cinema-QA-1.0.2-x86_64.flatpak', 'desktop'))
        for name in ['SHA256SUMS', 'Cinema-debug-win-x64.zip', 'Cinema-win-x64.exe.sig', 'Cinema-symbols-linux.tar.gz', 'source-linux.zip', 'README.md', 'Cinema.apk', 'VC_redist.x64.exe', 'ffmpeg-win-x64.zip', 'Cinema-tests-linux-x64.tar.gz']:
            self.assertIsNone(dc.classify(name, 'desktop'))
        self.assertIsNone(dc.classify('Cinema-win-x64.exe', 'android'))

    def test_stable_flatpak_is_listed_and_checksum_linked_without_a_card(self):
        repo = dc.REPOS['desktop']
        published = release(names=['Pirate-Cinema-Setup-1.0.3-win-x64.exe',
                                   'Pirate-Cinema-1.0.3-x86_64.AppImage',
                                   'Pirate-Cinema-1.0.3-x86_64.flatpak', 'Pirate-Cinema-QA-1.0.3-x86_64.flatpak', 'SHA256SUMS'])
        desktop = dc.normalize_release(repo, published)
        files, block = dc.make_files({'desktop': desktop})
        self.assertEqual(len([path for path in files if path.startswith('download/')]), 3)
        self.assertIn('Pirate-Cinema-1.0.3-x86_64.flatpak', block)
        self.assertNotIn('Pirate-Cinema-QA', block)
        self.assertIn(f"[SHA-256]({published['assets'][-1]['browser_download_url']})", block)
        published['assets'][-1]['state'] = 'new'
        _, block = dc.make_files({'desktop': dc.normalize_release(repo, published)})
        self.assertNotIn('[SHA-256]', block)

    def test_only_stable_releases(self):
        self.assertIsNone(dc.normalize_release(dc.REPOS['desktop'], release(tag='v1.0.2-qa'))['release'])
        for changes in [{'prerelease': True}, {'draft': True}, {'tag_name': 'nightly'}, {'name': 'v2.0-rc.1'}, {'name': 'snapshot'}]:
            self.assertIsNone(dc.normalize_release(dc.REPOS['desktop'], dict(release(), **changes))['release'])

    def test_independent_desktop_android_and_simultaneous_updates(self):
        old = data()
        for editions in [('desktop',), ('android',), ('desktop', 'android')]:
            def fetch(repo):
                k = next(k for k, v in dc.REPOS.items() if v == repo)
                return dc.normalize_release(repo, release(k, 'v2.0')) if k in editions else old[k]
            with patch.object(dc, 'fetch_release', side_effect=fetch):
                new = dc.refresh(old)
            for k in dc.REPOS:
                self.assertEqual(new[k]['release']['tag'], 'v2.0' if k in editions else 'v1.0')
            self.assertEqual(old, data())

    def test_partial_outage_and_rate_limit_keep_last_good_data(self):
        old = data()
        for error in [OSError('offline'), http.client.IncompleteRead(b''), urllib.error.HTTPError('', 403, 'rate limit', {}, None), urllib.error.HTTPError('', 500, 'server error', {}, None), ValueError('bad JSON')]:
            def fetch(repo):
                if repo == dc.REPOS['desktop']:
                    raise error
                return dc.normalize_release(repo, release('android', 'v3.0'))
            with patch.object(dc, 'fetch_release', side_effect=fetch):
                new = dc.refresh(old)
            self.assertEqual(new['desktop'], old['desktop'])
            self.assertEqual(new['android']['release']['tag'], 'v3.0')

    def test_no_stable_or_prerelease_only(self):
        with patch.object(dc, 'api', side_effect=urllib.error.HTTPError('', 404, 'not found', {}, None)):
            self.assertEqual(dc.fetch_release(dc.REPOS['android']), {'release': None})
        files, markdown = dc.make_files({'android': {'release': None}})
        self.assertIn('No stable release yet', markdown)
        self.assertIn('temporarily unavailable', markdown)
        self.assertFalse(any(x.startswith('download/') for x in files))

    def test_asset_pagination_and_duplicate_prevention(self):
        r = release(names=['Cinema-win-x64.exe'])
        asset = r['assets'][0]
        with patch.object(dc, 'api', side_effect=[r, [asset]*100, [asset]]) as api:
            result = dc.fetch_release(dc.REPOS['desktop'])
        self.assertEqual(len(result['release']['assets']), 1)
        self.assertIn('page=2', api.call_args_list[-1].args[0])

    def test_nightly_fallback_paginates(self):
        nightly = dict(release(), name='nightly')
        r = release()
        with patch.object(dc, 'api', side_effect=[nightly, [nightly]*100, [r], r['assets']]):
            self.assertEqual(dc.fetch_release(dc.REPOS['desktop'])['release']['tag'], 'v1.0')

    def test_assets_added_removed_renamed_new_arch_size(self):
        old = data()
        oldfiles, _ = dc.make_files(old)
        new = copy.deepcopy(old)
        r = release(names=['Cinema-linux-arm64.deb', 'Cinema-portable-win-x64.zip', 'Cinema-linux-x86_64.tar.gz'])
        r['assets'][0]['size'] = 9999999999
        new['desktop'] = dc.normalize_release(dc.REPOS['desktop'], r)
        files, markdown = dc.make_files(new)
        self.assertEqual(sum(p.startswith('download/desktop/') for p in files), 3)
        self.assertFalse(set(p for p in oldfiles if p.startswith('download/desktop/')) & set(files))
        self.assertIn('9.31 GiB', markdown)

    def test_xml_and_html_escape_untrusted_names(self):
        d = data()
        d['desktop']['release']['tag'] = '<script>&"bad'
        for svg in dc.make_files(d)[0].values():
            element = ET.fromstring(svg)
            self.assertFalse(element.findall('.//{http://www.w3.org/2000/svg}script'))
        self.assertNotIn('<script>', dc.make_files(d)[1])
        d['desktop'] = dc.normalize_release(dc.REPOS['desktop'], release(names=['Cinema-(x64)-win.exe']))
        self.assertIn('Cinema-%28x64%29-win.exe)', dc.make_files(d)[1])

    def test_links_reject_foreign_hosts_and_credentials(self):
        for url in ['https://evil.example/x', 'https://github.com.evil.example/a', 'https://github.com@evil.example/a', 'http://github.com/a', 'https://github.com/cyberboy1999/pirate-cinema/releases/download/v1/a.exe?token=bad']:
            r = release()
            r['assets'][0]['browser_download_url'] = url
            with self.assertRaises(ValueError):
                dc.normalize_release(dc.REPOS['desktop'], r)

    def test_readme_preserved_and_markers_validated(self):
        original = '# Pirate Cinema\n\nOriginal content\n'
        block = dc.START + '\nnew\n' + dc.END
        updated = dc.update_readme(original, block)
        self.assertEqual(dc.update_readme(updated, block), updated)
        self.assertTrue(updated.endswith('\nOriginal content\n'))
        for malformed in [dc.START, dc.END, dc.END + dc.START, dc.START + dc.START + dc.END]:
            with self.assertRaises(ValueError):
                dc.update_readme(malformed, block)

    def test_many_builds_and_long_names_remain_valid(self):
        d = data()
        d['desktop'] = dc.normalize_release(dc.REPOS['desktop'], release(names=[f'Cinema-{i}-linux-arm64.deb' for i in range(35)]))
        files, md = dc.make_files(d)
        self.assertEqual(md.count('width="260"'), 36)
        for value in files.values():
            ET.fromstring(value)

    def test_compact_row_and_independent_version_links(self):
        files, md = dc.make_files(data())
        self.assertNotIn('statistics', md)
        self.assertNotIn('### Desktop', md)
        self.assertNotIn('### Android', md)
        self.assertFalse(any('statistics' in path for path in files))
        row = next(line for line in md.splitlines() if 'download/desktop/' in line)
        self.assertEqual(row.count('width="260"'), 3)
        self.assertIn('download/android/', row)
        for edition, repo in dc.REPOS.items():
            self.assertIn(f'banner-{edition}.svg', md)
            self.assertIn(f'<a href="https://github.com/{repo}/releases/tag/v1.0">', md)
        self.assertNotIn('version-desktop.svg', md)
        self.assertNotIn('width="230"', md)
        self.assertIn('</a><a href=', md)
        self.assertIn('width="38%"', md)
        for mobile, total in [(False,1200),(True,600)]:
            suffix='-mobile' if mobile else ''
            for name, percent, offset in [('desktop',38,0),('android',30,38),('art',32,68)]:
                node=ET.fromstring(files[f'banner-{name}{suffix}.svg'])
                self.assertEqual(node.attrib['viewBox'], f'{total*offset//100} 0 {total*percent//100} 300')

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
            cmd = [sys.executable, str(ROOT / 'scripts/generate_download_center.py'), '--root', str(root), '--offline']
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
            cmd = [sys.executable, str(ROOT / 'scripts/generate_download_center.py'), '--root', str(root), '--offline']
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

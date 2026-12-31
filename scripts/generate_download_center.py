#!/usr/bin/env python3
"""Deterministic README artwork with permanent latest-release links. Python stdlib only."""
import argparse
import html
import hashlib
import json
import os
from pathlib import Path
import re
import tempfile

ROOT = Path(__file__).resolve().parents[1]
REPOS = {"desktop": "cyberboy1999/pirate-cinema", "android": "cyberboy1999/pirate-cinema-android"}
START, END = "<!-- DOWNLOAD_CENTER_START -->", "<!-- DOWNLOAD_CENTER_END -->"
THEME = {}
CARDS = (
    ('desktop', 'windows', 'Windows', 'x64', 'Installer', 'EXE'),
    ('desktop', 'appimage', 'Linux', 'x64', 'Portable', 'AppImage'),
    ('desktop', 'flatpak', 'Linux', 'x64', 'Package', 'Flatpak'),
    ('android', 'android', 'Android', 'ARM64 + ARMv7', 'Application', 'APK'),
)


def latest(edition):
    return f'https://github.com/{REPOS[edition]}/releases/latest'


def escaped(value):
    return html.escape(str(value), quote=True)


def clipped(value, limit):
    value = str(value)
    return value if len(value) <= limit else value[:limit - 1] + "…"


def text(x, y, value, size=20, fill="text", weight=400):
    return f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" fill="{THEME[fill]}">{escaped(value)}</text>'


def svg(width, height, title, body):
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" aria-labelledby="title" shape-rendering="geometricPrecision">
<title id="title">{escaped(title)}</title>
<defs>
<linearGradient id="surface" x2="0.7" y2="1"><stop stop-color="{THEME['elevated']}"/><stop offset="1" stop-color="{THEME['background']}"/></linearGradient>
<radialGradient id="light" cx="0.95" cy="0" r="1"><stop stop-color="{THEME['accent']}" stop-opacity=".08"/><stop offset="1" stop-color="{THEME['accent']}" stop-opacity="0"/></radialGradient>
<linearGradient id="edge" x2="1" y2="1"><stop stop-color="#ffffff" stop-opacity=".14"/><stop offset=".55" stop-color="#ffffff" stop-opacity=".04"/><stop offset="1" stop-color="#ffffff" stop-opacity=".07"/></linearGradient>
<linearGradient id="button" x1="0" y1="0" x2="1" y2="1"><stop stop-color="{THEME['accent']}"/><stop offset="1" stop-color="{THEME['accent_dark']}"/></linearGradient>
<filter id="smooth-icon" x="-8%" y="-8%" width="116%" height="116%" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="0.55"/></filter>
<filter id="smooth-logo" x="-5%" y="-5%" width="110%" height="110%" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="1.25"/></filter>
</defs>
<rect x="1" y="1" width="{width-2}" height="{height-2}" rx="28" fill="url(#surface)"/>
<rect x="1" y="1" width="{width-2}" height="{height-2}" rx="28" fill="url(#light)" stroke="url(#edge)"/>
<g font-family="{THEME['font']}">{body}</g></svg>\n'''


def icon(platform, x, y, scale=1):
    if platform == "Windows":
        path = '<path d="M0 5 27 1v27H0Zm31-5 33-5v33H31ZM0 32h27v27L0 55Zm31 0h33v33l-33-5Z"/>'
    elif platform == "Android":
        path = '<path d="m14 4-5-8 3-2 5 9a30 30 0 0 1 30 0l5-9 3 2-5 8a29 29 0 0 1 14 24H0A29 29 0 0 1 14 4ZM0 33h64v23a5 5 0 0 1-5 5h-7v10H42V61H22v10H12V61H5a5 5 0 0 1-5-5Z"/><g fill="#12151b"><circle cx="17" cy="16" r="3"/><circle cx="47" cy="16" r="3"/></g>'
    else:
        path = '<path d="M32 0C18 0 18 13 19 24 7 37 6 54 15 60l17-4 17 4c9-6 8-23-4-36C46 13 46 0 32 0Z"/><ellipse cx="32" cy="40" rx="13" ry="18" fill="#12151b"/><path d="m21 19 11 7 11-7-11-4ZM5 57l18-4 3 11H3Zm36-4 18 4 2 7H38Z"/><g fill="#12151b"><ellipse cx="26" cy="12" rx="3" ry="5"/><ellipse cx="38" cy="12" rx="3" ry="5"/></g>'
    return f'<g transform="translate({x} {y}) scale({scale})" fill="{THEME["text"]}" filter="url(#smooth-icon)">{path}</g>'


def card(asset):
    body = icon(asset['platform'], 24, 27, .56)
    body += text(77, 43, asset['platform'], 28, weight=650) + text(77, 69, asset['type'], 18, 'muted')
    body += text(24, 109, clipped(asset['architecture'], 27), 22, weight=600)
    body += text(24, 138, asset['format'], 18, 'muted')
    body += text(24, 182, 'Latest release', 18, 'muted')
    body += f'<rect x="217" y="155" width="159" height="39" rx="12" fill="url(#button)"/>'
    body += '<g stroke="#101319" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"><path d="M238 165v13m-5-5 5 5 5-5m-13 9v4h16v-4"/></g>'
    body += f'<text x="255" y="181" fill="{THEME["background"]}" font-size="16" font-weight="650">Open release</text>'
    return svg(400, 210, f"Latest {asset['platform']} {asset['format']} release", body)


def banner(mobile=False):
    width, height = (600, 210) if mobile else (1200, 220)
    logo = (ROOT / 'assets/readme/icons/brand.svg').read_text(encoding='utf-8')
    paths = re.search(r'<path[^>]+/>', logo).group()
    position = 'translate(410 31) scale(.31)' if mobile else 'translate(924 20) scale(.42)'
    accent = THEME['accent']
    body = f'<defs><radialGradient id="ship-glow" cx="82%" cy="56%" r="37%"><stop stop-color="{accent}" stop-opacity=".13"/><stop offset="1" stop-color="{accent}" stop-opacity="0"/></radialGradient><clipPath id="hero-clip"><rect x="2" y="2" width="{width-4}" height="{height-4}" rx="27"/></clipPath></defs>'
    body += f'<g clip-path="url(#hero-clip)"><rect width="{width}" height="{height}" fill="url(#ship-glow)"/>'
    # Subtle waves along the bottom, kept clear of the main typography.
    body += f'<g transform="scale({width/1200} 1)" fill="none" stroke="{accent}" stroke-width="1.5"><path d="M-30 187 Q100 172 235 190 T510 190 T790 181 T1060 192 T1230 175" opacity=".14"/><path d="M-20 201 Q105 183 250 202 T530 201 T820 191 T1090 203 T1240 191" opacity=".10"/><path d="M-30 215 Q125 200 285 217 T580 213 T870 206 T1160 215 T1240 208" opacity=".06"/></g></g>'
    body += f'<g transform="{position}" fill="{accent}" opacity=".98" filter="url(#smooth-logo)">{paths}</g>'
    body += text(36 if mobile else 72, 101 if mobile else 111, 'Pirate Cinema', 48 if mobile else 76, weight=650)
    body += text(39 if mobile else 77, 139 if mobile else 158, 'Your library. Your cinema.', 23 if mobile else 29, 'muted', 400)
    return svg(width, height, 'Pirate Cinema', body)


def make_files():
    desktop, mobile = banner(), banner(True)
    desktop_name = f'banner-{hashlib.sha256(desktop.encode()).hexdigest()[:12]}.svg'
    mobile_name = f'banner-mobile-{hashlib.sha256(mobile.encode()).hexdigest()[:12]}.svg'
    files = {desktop_name: desktop, mobile_name: mobile}
    hero = f'<p align="center"><picture><source media="(max-width: 600px)" srcset="assets/readme/{mobile_name}"><img src="assets/readme/{desktop_name}" alt="Pirate Cinema" width="100%"></picture></p>'
    links, details = [], []
    for edition, key, platform, architecture, kind, fmt in CARDS:
        artwork = card(dict(platform=platform, architecture=architecture, type=kind, format=fmt))
        path = f'download/{edition}/generated-{key}-{hashlib.sha256(artwork.encode()).hexdigest()[:12]}.svg'
        files[path] = artwork
        alt = f'Latest {platform} · {architecture} · {fmt} release'
        links.append(f'[<img src="assets/readme/{path}" alt="{escaped(alt)}" width="260">]({latest(edition)})')
    for edition, repo in REPOS.items():
        url = f'https://github.com/{repo}'
        details.append(f'{edition.title()}: [Latest release]({latest(edition)}) · [All releases]({url}/releases) · [Source]({url})')
    block = [START, hero, '',
             '## Download / Скачать', '', 'Stable builds only · Только стабильные сборки.', '',
             'Open the latest release and choose the matching file under Assets. / Откройте актуальный релиз и выберите нужный файл в Assets.', '',
             ' '.join(links), '', '<br>\n'.join(details), '',
             'Verify files against `SHA256SUMS` in release Assets. / Контрольные суммы находятся в файле `SHA256SUMS` релиза.', '',
             '[Report a bug / Сообщить об ошибке](https://github.com/cyberboy1999/pirate-cinema/issues) · [Documentation / Документация](COMPONENTS.md)', END]
    return files, '\n'.join(block)


def update_readme(original, block):
    if START in original or END in original:
        if original.count(START) != 1 or original.count(END) != 1 or original.index(START) > original.index(END):
            raise ValueError('Malformed download-center markers')
        return original[:original.index(START)] + block + original[original.index(END)+len(END):]
    lines = original.splitlines(keepends=True)
    if not lines or not lines[0].startswith('# '):
        raise ValueError('README must start with its existing title')
    return lines[0].rstrip('\r\n') + '\n\n' + block + '\n' + ''.join(lines[1:])


def write_changed(path, content):
    content = content.encode('utf-8')
    if path.exists() and path.read_bytes() == content:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    handle, temporary = tempfile.mkstemp(dir=path.parent, prefix='.download-center-')
    try:
        with os.fdopen(handle, 'wb') as stream:
            stream.write(content)
        os.replace(temporary, path)
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)


def main():
    global ROOT, THEME
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=ROOT)
    args = parser.parse_args()
    ROOT = args.root.resolve()
    base = ROOT / 'assets/readme'
    THEME = json.loads((base / 'theme.json').read_text(encoding='utf-8'))
    lock = ROOT / '.download-center.lock'
    try:
        descriptor = os.open(lock, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
    except FileExistsError:
        raise SystemExit('Another generator is running; retry after it exits. Check for an active process before removing a stale lock.')
    os.close(descriptor)
    try:
        files, block = make_files()
        readme = ROOT / 'README.md'
        updated = update_readme(readme.read_text(encoding='utf-8'), block)
        for path, content in files.items():
            write_changed(base / path, content)
        for path in base.glob('banner-*.svg'):
            if re.fullmatch(r'banner-(?:mobile-)?[0-9a-f]{12}\.svg', path.name) and path.name not in files:
                path.unlink()
        for edition in REPOS:
            for path in (base / 'download' / edition).glob('generated-*.svg'):
                if path.relative_to(base).as_posix() not in files:
                    path.unlink()
        write_changed(readme, updated)
    finally:
        lock.unlink()


if __name__ == '__main__':
    main()

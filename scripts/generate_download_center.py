#!/usr/bin/env python3
"""Deterministic README artwork from public release metadata. Python stdlib only."""
import argparse
import concurrent.futures
import hashlib
import html
import http.client
import json
import os
from pathlib import Path
import re
import sys
import tempfile
import urllib.error
import urllib.parse
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
REPOS = {"desktop": "cyberboy1999/pirate-cinema", "android": "cyberboy1999/pirate-cinema-android"}
START, END = "<!-- DOWNLOAD_CENTER_START -->", "<!-- DOWNLOAD_CENTER_END -->"
NIGHTLY = re.compile(r"nightly|snapshot|(?:^|[-_ ])(?:alpha|beta|rc|dev|qa)(?:\d|[-_. ]|$)", re.I)
FORMATS = (".tar.gz", ".tar.xz", ".appimage", ".flatpak", ".exe", ".msi", ".zip", ".deb", ".rpm", ".apk", ".apks", ".xapk")
THEME = {}


def api(path):
    # Never follow an API-supplied host or forward credentials outside api.github.com.
    if not path.startswith("/") or path.startswith("//"):
        raise ValueError("Invalid API path")
    headers = {"Accept": "application/vnd.github+json", "User-Agent": "PirateCinema-DownloadCenter", "X-GitHub-Api-Version": "2022-11-28"}
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    request = urllib.request.Request("https://api.github.com" + path, headers=headers)
    with urllib.request.urlopen(request, timeout=25) as response:
        return json.load(response)


def stable(release):
    return not release.get("draft") and not release.get("prerelease") and not NIGHTLY.search(str(release.get("tag_name", "")) + " " + str(release.get("name", "")))


def fetch_release(repo):
    try:
        release = api(f"/repos/{repo}/releases/latest")
    except urllib.error.HTTPError as error:
        if error.code != 404:
            raise
        error.close()
        release = None
    if release is not None and not stable(release):
        release = None
        page = 1
        while True:
            batch = api(f"/repos/{repo}/releases?per_page=100&page={page}")
            candidates = [r for r in batch if stable(r)]
            if candidates:
                release = candidates[0]
                break
            if len(batch) < 100:
                break
            page += 1
    if release is None:
        return {"release": None}
    assets, page = [], 1
    while True:
        batch = api(f"/repos/{repo}/releases/{int(release['id'])}/assets?per_page=100&page={page}")
        assets.extend(batch)
        if len(batch) < 100:
            break
        page += 1
    return normalize_release(repo, dict(release, assets=assets))


def safe_url(url, repo, download=False):
    parsed = urllib.parse.urlsplit(str(url))
    prefix = f"/{repo}/releases/" + ("download/" if download else "tag/")
    return parsed.scheme == "https" and parsed.netloc == "github.com" and parsed.path.startswith(prefix) and not parsed.query and not parsed.fragment and not re.search(r"[\x00-\x20]", str(url))


def classify(name, edition):
    lower = name.lower()
    if re.search(r"debug|symbols|\.pdb|checksum|sha\d|signature|\.sig|\.asc|source|sbom|vc[_-]?redist|ffmpeg|(?:^|[-_])(?:qa|tests?|runtime|dependencies)(?:[-_.]|$)", lower):
        return None
    fmt = next((f for f in FORMATS if lower.endswith(f)), None)
    if not fmt:
        return None
    if edition == "android":
        if fmt not in (".apk", ".apks", ".xapk"):
            return None
        platform = "Android"
    elif fmt in (".exe", ".msi") or re.search(r"(?:^|[-_])win(?:dows)?(?:[-_.]|\d)", lower):
        platform = "Windows"
    elif fmt in (".appimage", ".flatpak", ".deb", ".rpm") or "linux" in lower:
        platform = "Linux"
    else:
        return None
    architectures = []
    for label, pattern in [("ARM64", r"aarch64|arm64"), ("ARMv7", r"arm32|armv7|armeabi-v7a|armhf"), ("x64", r"x86_64|amd64|(?:^|[-_])x64(?:[-_.]|$)"), ("x86", r"i[3-6]86|(?:^|[-_])x86(?:[-.]|$)")]:
        if re.search(pattern, lower):
            architectures.append(label)
    if "universal" in lower:
        architectures = ["Universal"]
    kind = "Package"
    if "web-setup" in lower:
        kind = "Web installer"
    elif fmt in (".exe", ".msi"):
        kind = "Installer"
    elif fmt == ".appimage":
        kind = "Portable"
    elif fmt in (".zip", ".tar.gz", ".tar.xz"):
        kind = "Portable" if "portable" in lower else "Archive"
    elif fmt in (".apk", ".apks", ".xapk"):
        kind = "Universal" if "universal" in lower else "Application"
    return {"platform": platform, "architecture": " + ".join(architectures) or "Not specified", "type": kind, "format": fmt[1:].upper()}


def normalize_release(repo, release):
    if not stable(release):
        return {"release": None}
    if not safe_url(release.get("html_url"), repo):
        raise ValueError("Untrusted release URL")
    edition = next(k for k, v in REPOS.items() if v == repo)
    assets, seen = [], set()
    checksums = None
    for asset in release.get("assets", []):
        if asset.get("name") == "SHA256SUMS" and asset.get("state", "uploaded") == "uploaded":
            url = asset.get("browser_download_url")
            if safe_url(url, repo, True):
                checksums = url
            continue
        name = str(asset.get("name", ""))
        if edition == "desktop" and name.lower().endswith(".flatpak"):
            continue
        info = classify(name, edition)
        if not info or asset.get("state", "uploaded") != "uploaded":
            continue
        if not safe_url(asset.get("browser_download_url"), repo, True):
            raise ValueError("Untrusted asset URL")
        if asset["browser_download_url"] in seen:
            continue
        seen.add(asset["browser_download_url"])
        assets.append(dict(info, name=str(asset["name"]), url=asset["browser_download_url"], size=max(0, int(asset["size"])), downloads=max(0, int(asset.get("download_count", 0)))))
    order = {"Windows": 0, "Linux": 1, "Android": 2}
    return {"release": {"name": str(release.get("name") or release["tag_name"]), "tag": str(release["tag_name"]), "date": str(release.get("published_at", ""))[:10], "url": release["html_url"], "checksums": checksums, "assets": sorted(assets, key=lambda a: (order[a["platform"]], a["name"]))}}


def escaped(value):
    return html.escape(str(value), quote=True)


def clipped(value, limit):
    value = str(value)
    return value if len(value) <= limit else value[:limit - 1] + "вЂ¦"


def text(x, y, value, size=20, fill="text", weight=400):
    return f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" fill="{THEME[fill]}">{escaped(value)}</text>'


def svg(width, height, title, body):
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" aria-labelledby="title">
<title id="title">{escaped(title)}</title>
<defs>
<linearGradient id="surface" x2="0.7" y2="1"><stop stop-color="{THEME['elevated']}"/><stop offset="1" stop-color="{THEME['background']}"/></linearGradient>
<radialGradient id="light" cx="0.95" cy="0" r="1"><stop stop-color="{THEME['accent']}" stop-opacity=".12"/><stop offset="1" stop-color="{THEME['accent']}" stop-opacity="0"/></radialGradient>
<linearGradient id="edge" x2="1" y2="1"><stop stop-color="#ffffff" stop-opacity=".22"/><stop offset=".55" stop-color="#ffffff" stop-opacity=".04"/><stop offset="1" stop-color="#ffffff" stop-opacity=".1"/></linearGradient>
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
    return f'<g transform="translate({x} {y}) scale({scale})" fill="{THEME["text"]}">{path}</g>'


def size_label(value):
    return f"{value / 1048576:.1f} MiB" if value < 1073741824 else f"{value / 1073741824:.2f} GiB"


def card(asset, release):
    body = icon(asset['platform'], 24, 27, .56)
    body += text(77, 43, asset['platform'], 28, weight=650) + text(77, 69, asset['type'], 18, 'muted')
    body += text(24, 109, clipped(asset['architecture'], 27), 22, weight=600)
    body += text(24, 138, f"{asset['format']}  В·  {size_label(asset['size'])}", 18, 'muted')
    body += text(24, 182, clipped(release['tag'], 18), 18, 'muted')
    body += f'<rect x="217" y="155" width="159" height="39" rx="12" fill="{THEME["accent"]}"/>'
    body += '<g stroke="#08090c" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"><path d="M238 165v13m-5-5 5 5 5-5m-13 9v4h16v-4"/></g>'
    body += f'<text x="256" y="181" fill="{THEME["background"]}" font-size="18" font-weight="650">Download</text>'
    return svg(400, 210, f"Download {asset['name']}", body)


def banner(data, mobile=False):
    width, height = (600, 300) if mobile else (1200, 300)
    logo = (ROOT / 'assets/readme/icons/brand.svg').read_text(encoding='utf-8')
    paths = re.search(r'<path[^>]+/>', logo).group()
    body = f'<g transform="translate({width-205} 34) scale(.34)" fill="{THEME["accent"]}" opacity=".8">{paths}</g>'
    body += text(40, 85, 'Pirate Cinema', 43 if mobile else 64, weight=650)
    body += text(40, 133, 'Your library. Your screen.', 23 if mobile else 30)
    body += text(40, 171, 'Local-first streaming. Built with Rust.', 18 if mobile else 22, 'muted')
    body += text(40, 224 if mobile else 216, 'Windows  В·  Linux  В·  Android', 17, 'muted')
    for i, edition in enumerate(REPOS):
        release = data.get(edition, {}).get('release')
        label = f"{edition.title()} {release['tag'] if release else 'Releases'}"
        x = (24 if mobile else 40) if i == 0 else (244 if mobile else 480)
        body += text(x, 275, clipped(label, 20), 21 if mobile else 24, 'accent', 600)
    return svg(width, height, 'Pirate Cinema вЂ” Desktop and Android', body)


def banner_slice(image, offset, width, total):
    # One continuous scene, independently linked as adjacent README images.
    return image.replace(f'width="{total}" height="300" viewBox="0 0 {total} 300"',
                         f'width="{width}" height="300" viewBox="{offset} 0 {width} 300"', 1)


def md_text(value):
    return re.sub(r'([\\`*_{}\[\]<>|])', r'\\\1', str(value)).replace('\n', ' ').replace('\r', ' ')


def make_files(data):
    files = {'banner.svg': banner(data), 'banner-mobile.svg': banner(data, True)}
    pieces = []
    for name, percent, offset in [('desktop', 38, 0), ('android', 30, 38), ('art', 32, 68)]:
        for mobile, total in [(False, 1200), (True, 600)]:
            suffix = '-mobile' if mobile else ''
            files[f'banner-{name}{suffix}.svg'] = banner_slice(files[f'banner{suffix}.svg'], total*offset//100, total*percent//100, total)
        release = data.get(name, {}).get('release')
        alt = f"Pirate Cinema вЂ” {name.title()} {release['tag'] if release else 'Releases'}" if name in REPOS else 'Pirate Cinema ship mark'
        piece = f'<picture><source media="(max-width: 600px)" srcset="assets/readme/banner-{name}-mobile.svg"><img src="assets/readme/banner-{name}.svg" alt="{escaped(alt)}" width="{percent}%"></picture>'
        if name in REPOS:
            target = release['url'] if release else f'https://github.com/{REPOS[name]}/releases'
            piece = f'<a href="{escaped(target)}">{piece}</a>'
        pieces.append(piece)
    block = [START, '<p align="center">' + ''.join(pieces) + '</p>', '']
    links, details = [], []
    for edition, repo in REPOS.items():
        release = data.get(edition, {}).get('release')
        url = f'https://github.com/{repo}'
        change = release['url'] if release else f'{url}/releases'
        if release:
            for asset in release['assets']:
                key = hashlib.sha256(asset['url'].encode()).hexdigest()[:16]
                path = f'download/{edition}/generated-{key}.svg'
                files[path] = card(asset, release)
                alt = f"Download {asset['platform']} В· {asset['architecture']} В· {asset['type']} В· {asset['format']} В· {size_label(asset['size'])} В· {release['tag']}"
                target = urllib.parse.quote(asset['url'], safe=':/%')
                links += [f'[<img src="assets/readme/{path}" alt="{escaped(alt)}" width="260">]({target})']
            if not release['assets']:
                details += [f'{edition.title()}: no installable files / РЈСЃС‚Р°РЅРѕРІРѕС‡РЅС‹Рµ С„Р°Р№Р»С‹ РїРѕРєР° РЅРµ РѕРїСѓР±Р»РёРєРѕРІР°РЅС‹.']
        else:
            details += [f'{edition.title()}: ' + ('No stable release yet / РЎС‚Р°Р±РёР»СЊРЅРѕРіРѕ СЂРµР»РёР·Р° РїРѕРєР° РЅРµС‚.' if edition in data else 'Release data temporarily unavailable / Р”Р°РЅРЅС‹Рµ СЂРµР»РёР·Р° РІСЂРµРјРµРЅРЅРѕ РЅРµРґРѕСЃС‚СѓРїРЅС‹.')]
        details += [f'{edition.title()}: [Releases]({url}/releases) В· [Source]({url}) В· [Changelog]({change})' + (f' В· {md_text(release["date"])}' if release else '')]
        if release and release.get('checksums'):
            checksum_url = urllib.parse.quote(release['checksums'], safe=':/%')
            details[-1] += f' В· [SHA-256]({checksum_url})'
    block += ['## Download / РЎРєР°С‡Р°С‚СЊ', '', 'Stable builds only В· РўРѕР»СЊРєРѕ СЃС‚Р°Р±РёР»СЊРЅС‹Рµ СЃР±РѕСЂРєРё.', '', ' '.join(links), '', '<br>\n'.join(details), '', '[Report a bug / РЎРѕРѕР±С‰РёС‚СЊ РѕР± РѕС€РёР±РєРµ](https://github.com/cyberboy1999/pirate-cinema/issues) В· [Documentation / Р”РѕРєСѓРјРµРЅС‚Р°С†РёСЏ](COMPONENTS.md)', END]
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


def refresh(data):
    data = dict(data)
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
        futures = {edition: pool.submit(fetch_release, repo) for edition, repo in REPOS.items()}
        for edition, future in futures.items():
            try:
                data[edition] = future.result()
            except (OSError, http.client.HTTPException, ValueError, KeyError, TypeError) as error:
                if isinstance(error, urllib.error.HTTPError):
                    error.close()
                print(f'{edition}: API unavailable ({type(error).__name__}); preserving last-known metadata', file=sys.stderr)
    return data


def main():
    global ROOT, THEME
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=ROOT)
    parser.add_argument('--offline', action='store_true', help='Render last-known metadata without network')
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
        cache = base / 'release-data.json'
        data = json.loads(cache.read_text(encoding='utf-8')) if cache.exists() else {}
        if not args.offline:
            data = refresh(data)
        files, block = make_files(data)
        readme = ROOT / 'README.md'
        updated = update_readme(readme.read_text(encoding='utf-8'), block)
        for path, content in files.items():
            write_changed(base / path, content)
        for edition in REPOS:
            for path in (base / 'download' / edition).glob('generated-*.svg'):
                if path.relative_to(base).as_posix() not in files:
                    path.unlink()
        write_changed(cache, json.dumps(data, ensure_ascii=False, indent=2, sort_keys=True) + '\n')
        write_changed(readme, updated)
    finally:
        lock.unlink()


if __name__ == '__main__':
    main()

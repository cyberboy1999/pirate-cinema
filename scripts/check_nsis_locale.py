"""Verify that the default NSIS source decoding preserves both installer locales."""

import pathlib
import re
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parents[1]
script = root / "desktop-rust/installer.nsi"
contents = script.read_text(encoding="utf-8-sig")
lines = re.findall(r"^LangString .+$", contents, re.MULTILINE)
assert {language for language in ("RUSSIAN", "ENGLISH")
        if any(f"${{LANG_{language}}}" in line for line in lines)} == {"RUSSIAN", "ENGLISH"}
prompt = re.search(r'^!define MUI_LANGDLL_INFO "([^"]+)"', contents, re.MULTILINE).group(1)
compiled = subprocess.check_output(
    [sys.argv[1], "/OUTPUTCHARSET", "UTF8", "/PPO",
     "/DAPP_SOURCE=stage", "/DAPP_OUTPUT=unused.exe",
     f"/DAPP_ICON={root / 'build/icon.ico'}", "/DAPP_VERSION=1.0.2", str(script)],
    cwd=root,
).decode("utf-8-sig").replace("\r\n", "\n")
for line in lines:
    expected = line.replace(r"$\r", "").replace(r"$\n", "\n")
    assert expected in compiled, f"NSIS changed a localized string: {line}"
dialog = next(line for line in compiled.splitlines() if line.startswith("LangDLL::LangDialog"))
assert prompt in dialog and '"English"' in dialog and '"Русский"' in dialog
print(f"NSIS preserved the language dialog and {len(lines)} localized strings")

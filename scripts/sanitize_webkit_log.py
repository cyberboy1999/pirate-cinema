"""Keep diagnostic event types and HTTP status; omit headers, URLs and payloads."""

import json
import sys
from pathlib import Path


def sanitize_line(line):
    if not line.startswith("INSPECTOR "):
        return line
    try:
        event = json.loads(line.removeprefix("INSPECTOR "))
        method = event.get("method")
        status = event.get("params", {}).get("response", {}).get("status")
    except (ValueError, AttributeError):
        return "INSPECTOR [omitted]\n"
    methods = {
        "Network.requestWillBeSent", "Network.responseReceived",
        "Network.loadingFinished", "Network.loadingFailed", "Network.dataReceived",
        "Console.messageAdded",
    }
    summary = {"method": method if isinstance(method, str) and method in methods else "Other"}
    if type(status) is int and 100 <= status <= 599:
        summary["status"] = status
    return "INSPECTOR " + json.dumps(summary) + "\n"


if __name__ == "__main__":
    for argument in sys.argv[1:]:
        path = Path(argument)
        text = path.read_text(encoding="utf-8-sig")
        path.write_text("".join(map(sanitize_line, text.splitlines(keepends=True))), encoding="utf-8")

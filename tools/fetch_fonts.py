"""Download the bundled fonts if they are not in assets/fonts.

The app embeds Inter and JetBrains Mono at compile time, so these files must
exist before `cargo build`. They are fetched from the official releases when a
fresh checkout does not have them yet. Existing files are never overwritten.

Run it by hand:  python3 tools/fetch_fonts.py
"""

from __future__ import annotations

import io
import sys
import urllib.request
import zipfile
from pathlib import Path

INTER_ZIP = "https://github.com/rsms/inter/releases/download/v4.0/Inter-4.0.zip"
MONO_ZIP = "https://github.com/JetBrains/JetBrainsMono/releases/download/v2.304/JetBrainsMono-2.304.zip"

# destination file name -> (zip url, member path inside the zip)
FONTS = {
    "Inter-Regular.ttf": (INTER_ZIP, "extras/ttf/Inter-Regular.ttf"),
    "Inter-Medium.ttf": (INTER_ZIP, "extras/ttf/Inter-Medium.ttf"),
    "Inter-SemiBold.ttf": (INTER_ZIP, "extras/ttf/Inter-SemiBold.ttf"),
    "JetBrainsMono-Regular.ttf": (MONO_ZIP, "fonts/ttf/JetBrainsMono-Regular.ttf"),
    "JetBrainsMono-Medium.ttf": (MONO_ZIP, "fonts/ttf/JetBrainsMono-Medium.ttf"),
}


def download(url):
    print("downloading " + url)
    with urllib.request.urlopen(url, timeout=120) as response:
        return response.read()


def main():
    out_dir = Path(__file__).resolve().parent.parent / "assets" / "fonts"
    out_dir.mkdir(parents=True, exist_ok=True)

    missing = [name for name in FONTS if not (out_dir / name).is_file()]
    if not missing:
        print("all bundled fonts are present")
        return 0

    archives = {}
    for name in missing:
        url, member = FONTS[name]
        if url not in archives:
            archives[url] = download(url)
        with zipfile.ZipFile(io.BytesIO(archives[url])) as archive:
            data = archive.read(member)
        if not data:
            print(member + " is empty", file=sys.stderr)
            return 1
        (out_dir / name).write_bytes(data)
        print("wrote assets/fonts/" + name + " (" + str(len(data)) + " bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

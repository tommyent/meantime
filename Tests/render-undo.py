#!/usr/bin/env python3
"""Render production Undo with a full timer list without showing a window.

Run: python3 Tests/render-undo.py <output-directory>
Storage is isolated and all network requests fail.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

repo = Path(__file__).resolve().parents[1]
assert len(sys.argv) == 2, __doc__
output = Path(sys.argv[1]).resolve()
output.mkdir(parents=True, exist_ok=True)
work = Path(tempfile.mkdtemp(prefix="meantime-undo-render-"))
print(f"Isolated offscreen render: {work}", flush=True)
# Without Sparkle, so a test build downloads nothing: a stub stands in for the updater.
shutil.copytree(repo / "Sources", work / "Sources", ignore=shutil.ignore_patterns("Updates.swift"))
shutil.copy2(repo / "Tests/UpdatesStub.swift", work / "Sources/Updates.swift")
package = (repo / "Package.swift").read_text().splitlines(keepends=True)
assert sum('Sparkle"' in line for line in package) == 2, "Isolation hook changed: Package.swift's Sparkle lines"
(work / "Package.swift").write_text("".join(line for line in package if 'Sparkle"' not in line))
shutil.copy2(repo / "Tests/RenderUndo.swift", work / "Sources/main.swift")

def replace(file, old, new):
    path = work / "Sources" / file
    text = path.read_text()
    assert old in text, f"Isolation hook changed: {file}"
    path.write_text(text.replace(old, new))

replace("TimeMath.swift",
        "FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]",
        f"URL(fileURLWithPath: {json.dumps(str(work / 'data'))})")
replace("Freshbos.swift", "URLSession.shared", "OffscreenNetwork.session")
env = dict(os.environ, MEANTIME_RENDER_UNDO="1", NSUnbufferedIO="YES",
           CLANG_MODULE_CACHE_PATH=str(work / "clang-cache"),
           SWIFTPM_MODULECACHE_OVERRIDE=str(work / "swift-cache"))
subprocess.run(["swift", "build", "--package-path", str(work), "--disable-sandbox",
                "--cache-path", str(work / "cache"), "--config-path", str(work / "config"),
                "--security-path", str(work / "security"), "--manifest-cache", "local",
                "-Xcc", f"-fmodules-cache-path={work}/clang-cache",
                "-Xswiftc", "-module-cache-path", "-Xswiftc", str(work / "swift-cache")],
               env=env, check=True)
subprocess.run([str(work / ".build/debug/Meantime"), str(output)], env=env, check=True)
assert all((output / f"undo-{theme}.png").is_file() for theme in ["light", "dark"])

#!/usr/bin/env python3
"""Run the actual app model with isolated storage and URLProtocol responses.

No credentials, application state, or real network requests are used. The temporary
build is retained and printed for diagnosis. Run: python3 Tests/check.py
"""
from pathlib import Path
import os
import shutil
import subprocess
import tempfile
import sys

repo = Path(__file__).resolve().parents[1]
work = Path(tempfile.mkdtemp(prefix="meantime-check-"))
print(f"Isolated check: {work}", flush=True)
# Without Sparkle, so a test build downloads nothing: a stub stands in for the updater.
shutil.copytree(repo / "Sources", work / "Sources", ignore=shutil.ignore_patterns("Updates.swift"))
shutil.copy2(repo / "Tests/UpdatesStub.swift", work / "Sources/Updates.swift")
package = (repo / "Package.swift").read_text().splitlines(keepends=True)
assert sum('Sparkle"' in line for line in package) == 2, "Isolation hook changed: Package.swift's Sparkle lines"
(work / "Package.swift").write_text("".join(line for line in package if 'Sparkle"' not in line))
shutil.copy2(repo / "Tests/Regression.swift", work / "Sources/main.swift")
shutil.copy2(repo / "Tests/AuditRegression.swift", work / "Sources/AuditRegression.swift")
shutil.copy2(repo / "Tests/SharedCases.swift", work / "Sources/SharedCases.swift")

def replace(file, old, new):
    path = work / "Sources" / file
    text = path.read_text()
    assert old in text, f"Isolation hook changed: {file}"
    path.write_text(text.replace(old, new))

replace("TimeMath.swift",
        "FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]",
        f'URL(fileURLWithPath: "{work}/data")')
replace("Freshbos.swift", "URLSession.shared", "RegressionNetwork.session")
replace("TimeMath.swift", "try FileManager.default.moveItem(at: stateURL, to: corrupt)",
        'if ProcessInfo.processInfo.environment["MEANTIME_FAIL_QUARANTINE"] == "1" { throw CocoaError(.fileWriteNoPermission) }\n'
        '            try FileManager.default.moveItem(at: stateURL, to: corrupt)')
replace("AppModel.swift", "SMAppService.mainApp", "RegressionLoginService.shared")
replace("HotKey.swift", "RegisterEventHotKey(", "RegressionHotKey.register(")
replace("HotKey.swift", "UnregisterEventHotKey(", "RegressionHotKey.unregister(")
# Let the panel routing check supply an offscreen window and record requests to bring it forward.
replace("MeantimeApp.swift", "private var window: NSWindow?", "var window: NSWindow?")
present = "func presentWindow(stealFocus: Bool = true, openSettings: Bool = false) {"
replace("MeantimeApp.swift", present, present + "\n        if let test = window as? RegressionWindow { test.presented = true; return }")
env = dict(os.environ, CLANG_MODULE_CACHE_PATH=str(work / "clang-cache"),
           SWIFTPM_MODULECACHE_OVERRIDE=str(work / "swift-cache"), MEANTIME_REGRESSION="1", NSUnbufferedIO="YES",
           MEANTIME_SHARED_CASES=str(repo / "Tests/shared-cases.json"))
subprocess.run(["swift", "build", "--package-path", str(work), "--disable-sandbox",
                "--cache-path", str(work / "cache"), "--config-path", str(work / "config"),
                "--security-path", str(work / "security"), "--manifest-cache", "local",
                "-Xcc", f"-fmodules-cache-path={work}/clang-cache",
                "-Xswiftc", "-module-cache-path", "-Xswiftc", str(work / "swift-cache")],
               env=env, check=True)
result = subprocess.run([str(work / ".build/debug/Meantime")], env=env,
                        stdout=subprocess.PIPE, text=True)
print(result.stdout, end="", flush=True)
result.check_returncode()
assert "All regression checks passed" in result.stdout, "Regression app exited before completing checks"

# Exercise the actual release verifier against both rejected and accepted Mach-O stamps.
build = (repo / "build.sh").read_text()
assert build.index('/Meantime" --check') < build.index("python3 Tests/check.py") < build.index("codesign --force")
verifier = build.split("<<'PY'\n", 1)[1].split("\nPY\n", 1)[0]
sdk = subprocess.check_output(["xcrun", "--show-sdk-version"], text=True).strip()
probe = work / "sdk-probe"
shutil.copy2(work / ".build/debug/Meantime", probe)
for minimum, stamp, accepted in [("26.0", "25.0", False), ("14.0", sdk, False), ("26.0", sdk, True)]:
    subprocess.run(["xcrun", "vtool", "-set-build-version", "macos", minimum, stamp,
                    "-replace", "-output", str(probe), str(probe)], check=True)
    check = subprocess.run([sys.executable, "-c", verifier, str(probe), sdk], capture_output=True, text=True)
    assert (check.returncode == 0) == accepted, check.stdout + check.stderr
print("PASS: release build runs regression checks; its real SDK gate rejects an old SDK/minimum and accepts the installed SDK")

#!/usr/bin/env python3
"""Build a dng-code Dungeon extension into prebuilt binaries (and optionally install it).

Compiles each extension with `dng build --release` for every target into
<ext>/bin/<target>/main[.exe] and records the paths in its package.json under "dungeonBinaries".
dng-code runs those binaries directly, so users need neither `dng` nor Zig.

Usage:
    python build.py path/to/my-ext                     # all desktop targets
    python build.py path/to/my-ext --targets host      # only this machine
    python build.py path/to/my-ext --targets host --install   # + copy to ~/.dng-code/extensions
"""
import argparse
import json
import platform
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

SDK = Path(__file__).resolve().parent / "dngcode.dng"
DESKTOP = ["windows-x64", "windows-arm64", "linux-x64", "linux-arm64", "macos-x64", "macos-arm64"]


def host_target() -> str:
    os_name = {"Windows": "windows", "Linux": "linux", "Darwin": "macos"}[platform.system()]
    arch = {"amd64": "x64", "x86_64": "x64", "arm64": "arm64", "aarch64": "arm64"}[platform.machine().lower()]
    return f"{os_name}-{arch}"


def build(dng: str, ext: Path, entry: str, target: str) -> Path:
    exe_name = "main.exe" if target.startswith("windows") else "main"
    out = ext / "bin" / target / exe_name
    out.parent.mkdir(parents=True, exist_ok=True)
    src = (ext / entry).parent
    with tempfile.TemporaryDirectory(prefix=f"dngext-{ext.name}-") as tmp:
        staging = Path(tmp) / "src"
        shutil.copytree(src, staging, ignore=shutil.ignore_patterns("build"))
        shutil.copy(SDK, staging / "dngcode.dng")  # extensions just `import dngcode`
        cmd = [dng, "build", Path(entry).name, "--release", "--target", target, "-o", str(out)]
        res = subprocess.run(cmd, cwd=staging, capture_output=True, text=True, encoding="utf-8", errors="replace")
        if res.returncode != 0 or not out.exists():
            raise RuntimeError(f"{ext.name} [{target}] build failed:\n{res.stdout}{res.stderr}")
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--targets", default=",".join(DESKTOP), help="comma list, or 'host'")
    ap.add_argument("extensions", nargs="+", type=Path, help="extension folders (with package.json)")
    ap.add_argument("--install", action="store_true", help="copy to ~/.dng-code/extensions/<publisher>.<name>")
    args = ap.parse_args()

    dng = shutil.which("dng")
    if not dng:
        print("Không tìm thấy `dng` trong PATH (https://github.com/Txuan2000/dungeon-lang)", file=sys.stderr)
        return 1
    targets = [host_target()] if args.targets == "host" else [t.strip() for t in args.targets.split(",") if t.strip()]

    failed = 0
    for ext in args.extensions:
        ext = ext.resolve()
        pkg_path = ext / "package.json"
        pkg = json.loads(pkg_path.read_text(encoding="utf-8"))
        entry = pkg.get("dungeon")
        if not entry:
            print(f"✗ {ext.name}: package.json thiếu trường \"dungeon\"", file=sys.stderr)
            failed += 1
            continue
        binaries = dict(pkg.get("dungeonBinaries", {}))
        for target in targets:
            try:
                out = build(dng, ext, entry, target)
                binaries[target] = out.relative_to(ext).as_posix()
                print(f"✓ {ext.name:14} {target:14} {out.stat().st_size // 1024} KB")
            except RuntimeError as e:
                failed += 1
                print(f"✗ {e}", file=sys.stderr)
        pkg["dungeonBinaries"] = dict(sorted(binaries.items()))
        pkg_path.write_text(json.dumps(pkg, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        if args.install:
            dest = Path.home() / ".dng-code" / "extensions" / f"{pkg.get('publisher', 'local')}.{pkg['name']}"
            shutil.rmtree(dest, ignore_errors=True)
            shutil.copytree(ext, dest)
            print(f"→ đã cài vào {dest} (khởi động lại dng-code)")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""生成 GitHub Pages 站点：latest.json 供应用自更新，releases/ 为各版本说明"""

import argparse
import json
import shutil
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# 商店上架后安装包所在的国内源，与 GitHub Release 中的 .deb 为同一文件
STORE_POOL = "https://cardputer-zero-repo.oss-cn-shenzhen.aliyuncs.com/packages/pool/main/cardbili"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checksums", type=Path, required=True, help="Release 中的 SHA256SUMS")
    parser.add_argument("--out", type=Path, required=True, help="站点输出目录")
    args = parser.parse_args()

    manifest = json.loads((ROOT / "app-builder.json").read_text())
    version = manifest["version"]
    deb = f"cardbili_{version}_arm64.deb"
    checksums = {}
    for line in args.checksums.read_text().splitlines():
        digest, name = line.split(maxsplit=1)
        checksums[name.lstrip("*")] = digest
    if deb not in checksums:
        raise SystemExit(f"SHA256SUMS 中缺少 {deb}")

    notes = ROOT / f".github/releases/{version}.md"
    if not notes.is_file():
        raise SystemExit(f"缺少版本说明：{notes.relative_to(ROOT)}")

    repo = manifest["store"]["source_repo"]
    latest = {
        "version": version,
        "sha256": checksums[deb],
        "notes": notes.read_text(),
        "downloads": {
            "cn": f"{STORE_POOL}/{deb}",
            "global": f"{repo}/releases/download/v{version}/{deb}",
        },
    }
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "latest.json").write_text(json.dumps(latest, ensure_ascii=False, indent=2) + "\n")
    shutil.copytree(ROOT / ".github/releases", args.out / "releases", dirs_exist_ok=True)
    print(json.dumps(latest, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()

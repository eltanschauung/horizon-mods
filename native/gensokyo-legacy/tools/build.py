#!/usr/bin/env python3
"""Build one SDK package from the maintained native source and content snapshot."""

import argparse
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
MOD_ID = "horizon_gensokyo_legacy"


def add_item_models(project: Path) -> set[str]:
    """Link imported Minecraft 1.20 models from the current item definition directory."""
    assets = project / "assets" / MOD_ID
    definitions = assets / "items"
    definitions.mkdir(exist_ok=True)
    generated = set()
    for model in sorted((assets / "models" / "item").glob("*.json")):
        path = definitions / model.name
        if path.exists():
            continue
        path.write_text(json.dumps({"model": {
            "type": "minecraft:model",
            "model": f"{MOD_ID}:item/{model.stem}",
        }}, indent=2) + "\n")
        generated.add(path.relative_to(project).as_posix())
    return generated


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--assemble", action="store_true", help="Regenerate the content snapshot first")
    parser.add_argument("--tool", default="cargo-horizon-mod", help="Path to the SDK packaging tool")
    args = parser.parse_args()

    tool = shutil.which(args.tool)
    if tool is None:
        parser.error(f"SDK tool not found: {args.tool}")
    tool = Path(tool).resolve()

    if args.assemble:
        subprocess.run(["python3", ROOT / "tools" / "assemble.py"], check=True)

    output = ROOT / "target" / "horizon-mod"
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="gensokyo-sdk-", dir=output.parent) as temp:
        project = Path(temp)
        shutil.copytree(ROOT / "sdk", project, dirs_exist_ok=True, ignore=shutil.ignore_patterns(".horizon", "target"))
        for folder in ("assets", "data"):
            shutil.copytree(ROOT / "content" / folder, project / folder)
        generated_models = add_item_models(project)
        subprocess.run([tool, "build"], cwd=project, check=True)
        package = project / "target" / "horizon-mod" / f"{MOD_ID}.hmod"
        subprocess.run([tool, "check", package, "--json"], check=True)
        expected_content = {
            path.relative_to(ROOT / "content").as_posix()
            for folder in ("assets", "data")
            for path in (ROOT / "content" / folder).rglob("*")
            if path.is_file()
        }
        with ZipFile(package) as archive:
            missing = (expected_content | generated_models).difference(archive.namelist())
        if missing:
            raise SystemExit(f"Combined Gensokyo package is missing {len(missing)} content files.")
        destination = output / package.name
        package.replace(destination)
    print(destination)


if __name__ == "__main__":
    main()

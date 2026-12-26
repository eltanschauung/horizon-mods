"""Stage only the PACP sprites referenced by the generated models into a build copy."""
from pathlib import Path
import hashlib
import json
import sys
from zipfile import ZipFile

def stage(pack, sdk):
    sdk = sdk / "assets/eatinganimation/resourcepacks/frames"
    if hashlib.sha256(pack.read_bytes()).hexdigest() != "fbcf5a1e1ad7c9877dda90ecd0946368577b92f9743f1a8457e59d5f70a7a0eb":
        raise ValueError("Expected the bundled PACP 2.5.4 archive")
    frames = sorted((sdk / "assets/eatinganimation/models/item").glob("*.json"))
    if len(frames) != 120:
        raise ValueError("Expected all 120 animation models")
    with ZipFile(pack) as source:
        for frame in frames:
            sprite = json.loads(frame.read_text())["textures"]["layer0"]
            if sprite != "eatinganimationid:item/" + frame.stem:
                raise ValueError(frame)
            name = "assets/eatinganimationid/textures/item/" + frame.stem + ".png"
            dest = sdk / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(source.read(name))

if __name__ == "__main__":
    stage(Path(sys.argv[1]), Path(sys.argv[2]))

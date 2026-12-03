#!/usr/bin/env python3
"""Bake guarded Horizon placements from Biomes O' Plenty's Java Nether features.

Reference: Glitchfiend/BiomesOPlenty 26.3, 1ca2a924. See BOPNetherPlacements,
BOPNetherFeatures, BrambleFeature and BrambleBlock. Uses the distributed
Horizon pack for tree and bramble shapes.
Run with the source .hmod and the content-fixes/biomesoplenty directory.
"""
import gzip
import io
import json
from pathlib import Path
import struct
import sys
from zipfile import ZipFile

NS = "biomesoplenty:"
DATA = Path("data/biomesoplenty")
NETHER_GROUND = ("minecraft:netherrack", "minecraft:blackstone")
DIRECTIONS = {
    "up": (0, 1, 0), "down": (0, -1, 0), "north": (0, 0, -1),
    "south": (0, 0, 1), "west": (-1, 0, 0), "east": (1, 0, 0),
}
CRYSTALS = ("small_rose_quartz_bud", "medium_rose_quartz_bud",
            "large_rose_quartz_bud", "rose_quartz_cluster")


def state(name, **properties):
    return {"id": name, **({"properties": properties} if properties else {})}


def read_template(raw):
    f = io.BytesIO(gzip.decompress(raw))

    def num(fmt):
        return struct.unpack(">" + fmt, f.read(struct.calcsize(fmt)))[0]

    def string():
        return f.read(num("H")).decode()

    def value(kind):
        if kind in (1, 2, 3, 4, 5, 6):
            return num("bhiqfd"[kind-1])
        if kind == 8:
            return string()
        if kind == 9:
            element, count = num("B"), num("i")
            return [value(element) for _ in range(count)]
        if kind == 10:
            fields = {}
            while kind := num("B"):
                name = string()
                fields[name] = value(kind)
            return fields
        raise ValueError(f"Unexpected tag type {kind} in baked template")

    assert num("B") == 10
    string()
    return value(10)


def nbt_string(value):
    raw = value.encode()
    return struct.pack(">H", len(raw)) + raw


def compound(**fields):
    return b"".join(bytes([kind]) + nbt_string(key) + data
                    for key, (kind, data) in fields.items()) + b"\0"


def nbt_list(kind, data):
    return bytes([kind]) + struct.pack(">i", len(data)) + b"".join(data)


def position(pos):
    return 9, nbt_list(3, [struct.pack(">i", coord) for coord in pos])


def block_state(data):
    assert "id" in data or "Name" in data, data
    props = data.get("properties", data.get("Properties", {}))
    fields = {"id": (8, nbt_string(data.get("id") or data["Name"]))}
    if props:
        fields["properties"] = (10, compound(**{k: (8, nbt_string(v)) for k, v in props.items()}))
    return compound(**fields)


def write_template(out, name, blocks, supports, base_y=0, ground=NETHER_GROUND):
    """Keep each output voxel clear, and require real ground at the support points."""
    rx = max(abs(x) for x, _, _ in blocks)
    rz = max(abs(z) for _, _, z in blocks)

    def shift(pos):
        x, y, z = pos
        return x + rx, y - base_y, z + rz

    palette = []
    entries = []
    for pos, material in sorted(blocks.items()):
        encoded = block_state(material)
        if encoded not in palette:
            palette.append(encoded)
        entries.append(compound(pos=position(shift(pos)),
                                state=(3, struct.pack(">i", palette.index(encoded)))))
    air_tag, ground_tag = (1, b"\1"), (1, b"\1")
    environment = [
        compound(pos=position(shift(pos)), air=air_tag) for pos in sorted(blocks)
    ] + [
        compound(pos=position(shift(pos)), ground=ground_tag) for pos in sorted(set(supports))
    ]
    assert all(pos not in blocks for pos in supports)
    raw = b"\x0a\0\0" + compound(
        DataVersion=(3, struct.pack(">i", 4325)),
        size=position((2*rx+1, max(y for _, y, _ in blocks)-base_y+1, 2*rz+1)),
        palette=(9, nbt_list(10, palette)),
        blocks=(9, nbt_list(10, entries)),
        entities=(9, nbt_list(10, [])),
        **{"horizon:allowed_ground": (9, nbt_list(10, [block_state(state(b)) for b in ground])),
           "horizon:environment": (9, nbt_list(10, environment))},
    )
    path = out / DATA / "structure/nether_restored" / (name + ".nbt")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(gzip.compress(raw, mtime=0))
    return NS + "nether_restored/" + name


def write_json(out, directory, name, value):
    path = out / DATA / directory / (name + ".json")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2) + "\n")


def modifier(kind, **fields):
    return {"type": "minecraft:" + kind, **fields}


def placed(feature, *placement):
    return {"feature": feature, "placement": list(placement)}


def guarded_templates(ids, bottom=0, weights=None):
    weights = [1]*len(ids) if weights is None else weights
    return modifier("template", templates=[
        {"weight": w, "data": {"id": name, "rotations": ["none"]}}
        for name, w in zip(ids, weights, strict=True)
    ], offset=[0, bottom, 0], require_environment=True)


def matching(blocks, offset=None):
    return modifier("matching_blocks", blocks=list(blocks),
                    **({"offset": list(offset)} if offset is not None else {}))


AIR = modifier("matching_block_tag", tag="minecraft:air")
BIOME = modifier("biome")
FLOOR = modifier("block_predicate_filter", predicate=modifier(
    "all_of", predicates=[AIR, matching(NETHER_GROUND, (0, -1, 0))]))


def uniform(count):
    return [modifier("count", count=count), modifier("in_square"), modifier(
        "height_range", height=modifier("uniform", min_inclusive={"absolute": 8},
                                        max_inclusive={"absolute": 119})), BIOME]


def surface(count):
    return [modifier("count_on_every_layer", count=count), BIOME, FLOOR]


def scan(direction):
    step = DIRECTIONS[direction]
    target = modifier("all_of", predicates=[AIR, matching(NETHER_GROUND, step)])
    return modifier("environment_scan", direction_of_search=direction,
                    allowed_search_condition=AIR, target_condition=target, max_steps=16)


def source_shape(source, name, index):
    d = read_template(source.read(f"data/biomesoplenty/structure/baked/{name}/{index}.nbt"))
    return d, {
        tuple(b["pos"]): d["palette"][b["state"]]
        for b in d["blocks"]
        if (d["palette"][b["state"]].get("id") or d["palette"][b["state"]].get("Name"))
           not in ("minecraft:air", "minecraft:cave_air", "minecraft:structure_void")
    }


def rebase(blocks, center):
    return {tuple(p[i] - center[i] for i in range(3)): s for p, s in blocks.items()}


def relative(pos, direction, sign=1):
    return tuple(a + sign * b for a, b in zip(pos, direction))


def rooted_bramble(template, blocks):
    """Keep one rooted stem network and the leaves it actually supports."""
    stems = {pos for pos, material in blocks.items()
             if (material.get("id") or material.get("Name")) == NS+"bramble"}
    roots = stems.intersection(
        relative(cell["pos"], DIRECTIONS["up"])
        for cell in template["horizon:environment"] if cell.get("ground")
    )
    # The captured feature contains several plants. Keep the largest network
    # that can be transplanted onto a single Nether floor.
    base_y = min(y for _, y, _ in roots)
    remaining = {pos for pos in stems if pos[1] >= base_y}
    best_root, best = None, set()
    for root in sorted(p for p in roots if p[1] == base_y):
        if root not in remaining:
            continue
        network = {root}
        remaining.remove(root)
        frontier = [root]
        while frontier:
            pos = frontier.pop()
            for direction in DIRECTIONS.values():
                neighbor = relative(pos, direction)
                if neighbor in remaining:
                    remaining.remove(neighbor)
                    network.add(neighbor)
                    frontier.append(neighbor)
        if len(network) > len(best):
            best_root, best = root, network

    leaves = {}
    for pos, material in blocks.items():
        if pos[1] < base_y or (material.get("id") or material.get("Name")) != NS+"bramble_leaves":
            continue
        face = material.get("properties", material.get("Properties", {}))["facing"]
        if relative(pos, DIRECTIONS[face], -1) in best:
            leaves[pos] = face
    result = {pos: state(NS+"bramble_leaves", facing=face) for pos, face in leaves.items()}
    for pos in best:
        connections = {}
        for face, direction in DIRECTIONS.items():
            neighbor = relative(pos, direction)
            connected = (neighbor in best or leaves.get(neighbor) == face
                         or (pos == best_root and face == "down"))
            connections[face] = str(connected).lower()
        result[pos] = state(NS+"bramble", **connections)
    return rebase(result, best_root)


def restore_brambles(source, out):
    block = json.loads(source.read(f"data/biomesoplenty/horizon/block/bramble.json"))
    # Upstream is a PipeBlock. The chorus template alone schedules stems
    # for removal when their Nether neighbors update.
    block["connects_to"] = "#"+NS+"bramble_connections"
    write_json(out, "horizon/block", "bramble", block)
    write_json(out, "tags/block", "bramble_connections", {
        "values": [NS+"bramble_leaves", *NETHER_GROUND, "#minecraft:dirt", "minecraft:farmland"],
    })
    # The original pipe stem also stands up to flowing lava. The port's fluid
    # tag could wash out a stem independently of its leaves.
    fluid_tag = Path("data/minecraft/tags/block/washed_away_by_fluids.json")
    fluids = json.loads(source.read(str(fluid_tag)))
    fluids["values"] = [value for value in fluids["values"] if value != NS+"bramble"]
    (out / fluid_tag).parent.mkdir(parents=True, exist_ok=True)
    (out / fluid_tag).write_text(json.dumps(fluids, indent=2) + "\n")
    brambles = []
    for index in range(8):
        template, captured = source_shape(source, "nether_bramble", index)
        blocks = rooted_bramble(template, captured)
        brambles.append(write_template(out, f"bramble_{index}", blocks, [(0, -1, 0)]))
    write_json(out, "worldgen/feature", "nether_bramble", guarded_templates(brambles))
    write_json(out, "worldgen/placed_feature", "nether_bramble", placed(NS+"nether_bramble", *surface(12)))


def make(source, out):
    wf, wp = "worldgen/feature", "worldgen/placed_feature"

    # Crystal buds of all sizes grow on floors, ceilings, and walls.
    buds, bud_weights = [], []
    for face, offset in DIRECTIONS.items():
        support = tuple(-v for v in offset)
        for material, weight in zip(CRYSTALS, (1, 1, 3, 1)):
            blocks = {(0, 0, 0): state(NS+material, facing=face, waterlogged="false")}
            buds.append(write_template(out, f"{material}_{face}", blocks, [support]))
            bud_weights.append(weight)
    write_json(out, wf, "small_crystal", guarded_templates(buds, weights=bud_weights))
    write_json(out, wp, "small_crystal", placed(NS+"small_crystal", *uniform(160)))

    # Stalagmites and stalactites use tapered, terrain-anchored quartz shapes.
    for direction, feature in (("down", "large_rose_quartz"), ("up", "large_rose_quartz_ceiling")):
        sign = 1 if direction == "down" else -1
        bottom = 0 if sign == 1 else -10
        ids = []
        for variant, height in enumerate((3, 5, 7, 9)):
            blocks = {}
            for level in range(height):
                radius = (1.2 + variant * 0.48) * (height-level) / height
                drift = 1 if variant > 1 and level > height//2 else 0
                for x in range(-4, 5):
                    for z in range(-4, 5):
                        if (x-drift)**2 + z*z <= radius*radius:
                            blocks[x, sign*level, z] = state(NS+"rose_quartz_block")
            ids.append(write_template(out, f"rose_quartz_{direction}_{variant}", blocks,
                                      [(0, -sign, 0)], bottom))
        write_json(out, wf, feature, guarded_templates(ids, bottom, weights=[4, 3, 2, 1]))
        placement = surface(8) if direction == "down" else [*uniform(40), scan(direction), BIOME]
        write_json(out, wp, feature, placed(NS+feature, *placement))
    biome = json.loads(source.read("data/biomesoplenty/worldgen/biome/crystalline_chasm.json"))
    for features in biome["features"]:
        if NS+"large_rose_quartz" in features and NS+"large_rose_quartz_ceiling" not in features:
            features.append(NS+"large_rose_quartz_ceiling")
    write_json(out, "worldgen/biome", "crystalline_chasm", biome)

    # Keep the existing Hellbark and bramble shapes. Replace the captured Overworld
    # environment with clearance at the actual destination and one Nether anchor.
    trees, weights = [], []
    for model, weight in (("hellbark_tree", 3), ("big_hellbark_tree", 2)):
        for index in range(8):
            _, blocks = source_shape(source, model, index)
            base = min((p for p, s in blocks.items() if (s.get("id") or s.get("Name")) == NS+"hellbark_log"),
                       key=lambda p: (p[1],p[0],p[2]))
            tree = {pos: material for pos, material in rebase(blocks, base).items()
                    if pos[1] >= 0 and (material.get("id") or material.get("Name")).startswith(NS)}
            trees.append(write_template(out, f"{model}_{index}", tree, [(0,-1,0)]))
            weights.append(weight)
    write_json(out, wf, "trees_undergrowth", guarded_templates(trees, weights=weights))
    write_json(out, wp, "trees_undergrowth", placed(NS+"trees_undergrowth", *surface(8)))

    restore_brambles(source, out)

    vines = []
    for face in ("north", "south", "west", "east"):
        side = DIRECTIONS[face]
        for length in (5, 9, 14):
            blocks = {(0,-i,0):state(NS+"willow_vine", **{face:"true"}) for i in range(length)}
            vines.append(write_template(out, f"vine_{face}_{length}", blocks, [(0,1,0),side], -13))
    write_json(out, wf, "nether_vines", guarded_templates(vines, -13))
    write_json(out, wp, "nether_vines", placed(NS+"nether_vines", *uniform(36), scan("up"), BIOME))

    for placement, feature, material, count in (
        ("flower_undergrowth", "undergrowth_flowers", "burning_blossom", 5),
        ("sprouts_undergrowth", "sprouts_undergrowth", "sprout", 9),
        ("dead_grass_45", "undergrowth_dead_grass", "dead_grass", 7),
    ):
        # Wither rose shares the ordinary vegetation substrate and also accepts
        # netherrack. Its contact effect is keyed to the vanilla block ID.
        block = json.loads(source.read(f"data/biomesoplenty/horizon/block/{material}.json"))
        block["template"] = "minecraft:wither_rose"
        write_json(out, "horizon/block", material, block)
        write_json(out, wf, feature, modifier("simple_block", to_place=state(NS+material)))
        write_json(out, wp, placement, placed(NS+feature, *surface(count)))



if __name__ == "__main__":
    with ZipFile(sys.argv[1]) as source:
        make(source, Path(sys.argv[2]))

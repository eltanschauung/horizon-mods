"""Biomes and vanilla feature placements for the procedural bamboo forest."""
import json

from import_jar import NS


def add(out, write):
    worldgen = out / f'data/{NS}/worldgen'

    def placed(name, feature, count, *, predicates=()):
        placement = [
            {'type': 'minecraft:count', 'count': count},
            {'type': 'minecraft:in_square'},
            {'type': 'minecraft:heightmap', 'heightmap': 'MOTION_BLOCKING_NO_LEAVES'},
            {'type': 'minecraft:surface_water_depth_filter', 'max_water_depth': 0},
            {'type': 'minecraft:biome'},
        ]
        placement.extend(predicates)
        write(worldgen / f'placed_feature/bamboo_forest/{name}.json',
              {'feature': feature, 'placement': placement})
        return f'{NS}:bamboo_forest/{name}'

    bushes = placed('bushes', 'minecraft:jungle_bush', 10)
    jungle = placed('jungle_trees', 'minecraft:jungle_tree_no_vine', 4)
    # The vanilla survival rule accepts bamboo beneath a stalk. Require
    # ground here so repeated heightmap hits cannot extend an existing stalk.
    below = [0, -1, 0]
    bamboo_ground = {'type': 'minecraft:block_predicate_filter', 'predicate': {
        'type': 'minecraft:any_of',
        'predicates': [
            {'type': 'minecraft:matching_block_tag', 'tag': 'minecraft:sand', 'offset': below},
            {'type': 'minecraft:matching_block_tag', 'tag': 'minecraft:substrate_overworld', 'offset': below},
            {'type': 'minecraft:matching_blocks',
             'blocks': ['minecraft:gravel', 'minecraft:suspicious_gravel'], 'offset': below},
        ],
    }}
    bamboo = placed('understory_bamboo', 'minecraft:bamboo_no_podzol', 22,
                    predicates=[bamboo_ground])
    path = worldgen / 'biome/bamboo_forest_of_the_lost.json'
    forest = json.loads(path.read_text())
    # Match Jungle's vegetation color and its vanilla cave and ravine carvers.
    forest.update(temperature=.95, downfall=.90,
                  carvers=['minecraft:cave', 'minecraft:cave_extra_underground', 'minecraft:canyon'])
    forest['effects'] = {
        'water_color': '#3f76e4',
        'mood_sound': forest['effects']['mood_sound'],
    }
    forest['attributes'].pop('minecraft:visual/water_fog_color', None)
    forest['features'][6] = [
        feature for feature in forest['features'][6]
        if feature != f'{NS}:gensokyo_biome/bamboo_forest_mud'
    ]
    forest['features'][9] = [
        'minecraft:glow_lichen', jungle, bushes, bamboo,
        'minecraft:patch_grass_jungle', 'minecraft:patch_sugar_cane',
    ]
    write(path, forest)

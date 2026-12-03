"""Build Bamboo Forest of the Lost from the current vanilla Bamboo Jungle."""
import json
from zipfile import ZipFile

from import_jar import NS


def add(out, write, minecraft_jar):
    worldgen = out / f'data/{NS}/worldgen'
    path = worldgen / 'biome/bamboo_forest_of_the_lost.json'

    with ZipFile(minecraft_jar) as jar:
        def vanilla(kind, name):
            return json.loads(jar.read(f'data/minecraft/worldgen/{kind}/{name}.json'))

        forest = vanilla('biome', 'bamboo_jungle')
        jungle = vanilla('biome', 'jungle')
        bamboo_placement = vanilla('placed_feature', 'bamboo')
        vegetation = vanilla('feature', 'bamboo_vegetation')
        vegetation_placement = vanilla('placed_feature', 'bamboo_vegetation')

    spawns = forest['attributes']['minecraft:gameplay/natural_mob_spawns']['argument']
    spawns['spawns_by_category']['creature'] = [
        spawn for spawn in spawns['spawns_by_category']['creature']
        if spawn['type'] != 'minecraft:panda'
    ]

    namespace = f'{NS}:bamboo_forest'
    bamboo = {'type': f'{NS}:lost_bamboo', 'podzol_probability': 0.03}
    bamboo_placement['feature'] = f'{namespace}/bamboo_some_podzol'
    grove_filter = {'type': f'{NS}:bamboo_grove', 'trees': False}
    # Both features use the same x/z partition after choosing each candidate.
    bamboo_placement['placement'].insert(2, grove_filter)
    vegetation_placement['placement'].insert(2, dict(grove_filter, trees=True))
    # Heightmap placement can land on a stalk placed earlier in the same pass.
    bamboo_placement['placement'].append({
        'type': 'minecraft:block_predicate_filter',
        'predicate': {
            'type': 'minecraft:not',
            'predicate': {
                'type': 'minecraft:matching_block_tag',
                'tag': f'{NS}:bamboo_stalks_and_shoots',
                'offset': [0, -1, 0],
            },
        },
    })
    # Keep the first branch (large oak) and every vanilla attempt/chance.
    for branch in vegetation['features']:
        if branch['feature'] == 'minecraft:mega_jungle_tree_checked':
            branch['feature'] = 'minecraft:jungle_bush'
    # Jungle's standalone grass patch supplies all grass for this biome.
    vegetation['default'] = {'feature': {'type': 'minecraft:no_op'}, 'placement': []}
    vegetation_placement['feature'] = f'{namespace}/bamboo_vegetation'

    grass = next(feature for row in jungle['features'] for feature in row
                 if feature == 'minecraft:patch_grass_jungle')
    replacements = {
        'minecraft:bamboo': f'{namespace}/bamboo',
        'minecraft:bamboo_vegetation': f'{namespace}/bamboo_vegetation',
        'minecraft:patch_grass_jungle': grass,
    }
    forest['features'] = [[replacements.get(feature, feature) for feature in row]
                          for row in forest['features']]

    write(out / f'data/{NS}/tags/block/bamboo_stalks_and_shoots.json', {
        'values': ['minecraft:bamboo', 'minecraft:bamboo_sapling',
                   f'{NS}:bamboo_of_the_lost', f'{NS}:bushy_bamboo_of_the_lost',
                   {'id': 'lunatic:bushy_bamboo', 'required': False},
                   {'id': 'lunatic:bushy_bamboo_shoot', 'required': False}],
    })
    write(worldgen / 'feature/bamboo_forest/bamboo_some_podzol.json', bamboo)
    write(worldgen / 'feature/bamboo_forest/bamboo_vegetation.json', vegetation)
    write(worldgen / 'placed_feature/bamboo_forest/bamboo.json', bamboo_placement)
    write(worldgen / 'placed_feature/bamboo_forest/bamboo_vegetation.json', vegetation_placement)
    for unused in (
        'configured_feature/gensokyo_biome/bamboo_forest_mud_disk.json',
        'placed_feature/gensokyo_biome/bamboo_forest_mud.json',
        'placed_feature/gensokyo_biome/bamboo_dense.json',
        'placed_feature/gensokyo_biome/bamboo_sparse.json',
    ):
        (worldgen / unused).unlink()
    write(path, forest)

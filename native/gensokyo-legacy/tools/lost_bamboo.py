"""Generate Lost Bamboo's two block items and wider Minecraft bamboo models."""
import json
from zipfile import ZipFile

from import_jar import NS

BAMBOO = (
    ('bamboo_of_the_lost', 'Bamboo of the Lost', 1.5, 1.5),
    ('bushy_bamboo_of_the_lost', 'Bushy Bamboo of the Lost', 3.0, 3.0),
)


def add(out, write, minecraft_jar):
    data = out / f'data/{NS}'
    assets = out / f'assets/{NS}'
    tab = data / 'horizon/creative_tab/nature.json'
    creative = json.loads(tab.read_text())
    language = assets / 'lang/en_us.json'
    translations = json.loads(language.read_text())

    with ZipFile(minecraft_jar) as jar:
        def asset(path):
            return json.loads(jar.read(f'assets/minecraft/{path}.json'))

        for name, title, stalk_width, leaf_width in BAMBOO:
            block_id = f'{NS}:{name}'
            translation = f'block.{NS}.{name}'
            translations[translation] = title
            creative['items'].append(block_id)
            write(data / f'horizon/block/{name}.json', {
                'template': 'minecraft:bamboo',
                'item': True,
                'default_state': {'age': '0', 'leaves': 'none', 'stage': '0'},
                'components': {'minecraft:item_name': {'translate': translation}},
            })
            write(data / f'loot_table/blocks/{name}.json', {
                'type': 'minecraft:block',
                'pools': [{'rolls': 1, 'entries': [{'type': 'minecraft:item', 'name': block_id}]}],
            })
            write(assets / f'items/{name}.json', asset('items/bamboo'))
            blockstate = asset('blockstates/bamboo')
            for part in blockstate['multipart']:
                models = part['apply'] if isinstance(part['apply'], list) else [part['apply']]
                for choice in models:
                    original = choice['model'].split(':', 1)[1]
                    model = asset(f'models/{original}')
                    model_name = f'{name}/{original.split("/")[-1]}'
                    scale = leaf_width if 'leaves' in original else stalk_width
                    for box in model['elements']:
                        for corner in ('from', 'to'):
                            for axis in (0, 2):
                                box[corner][axis] = round(8 + (box[corner][axis] - 8) * scale, 4)
                    write(assets / f'models/block/{model_name}.json', model)
                    choice['model'] = f'{NS}:block/{model_name}'
            write(assets / f'blockstates/{name}.json', blockstate)

    write(assets / 'lang/en_us.json', translations)
    write(tab, creative)
    write(assets / "horizon/block_colors.json", {f"{NS}:{name}": ["foliage"] for name, *_ in BAMBOO})
    write(out / 'data/minecraft/tags/block/supports_bamboo.json', {
        'values': [f'{NS}:{name}' for name, *_ in BAMBOO],
    })

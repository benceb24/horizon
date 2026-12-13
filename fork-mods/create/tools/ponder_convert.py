"""Rough transliteration of a decompiled Create ponder scene file (`*Scenes.java`) into the port's
scene DSL (`src/ponder/scenes/`, see status/p3.md). Prints Rust; what it can't map (lambdas with
block entity classes, string concatenation, unusual chains) stays Java and needs fixing by hand.

    python3 tools/ponder_convert.py <path>/FanScenes.java > /tmp/fan.rs
"""
import re
import sys

src = open(sys.argv[1]).read()

def snake(name):
    s = re.sub(r'([a-z0-9])([A-Z])', r'\1_\2', name)
    return s.lower()

def const_id(c):
    return c.lower()

DIRS = {'UP': 'Up', 'DOWN': 'Down', 'NORTH': 'North', 'SOUTH': 'South', 'EAST': 'East', 'WEST': 'West'}

# Split into methods.
methods = re.findall(r'public static void (\w+)\(SceneBuilder \w+, SceneBuildingUtil util\) \{\n(.*?)\n   \}\n', src, re.S)

out = []
for name, body in methods:
    lines = body.split('\n')
    sel_vars = set()
    stack_vars = set()
    res = []
    for raw in lines:
        l = raw
        s = l.strip()
        if s.startswith('CreateSceneBuilder scene = new CreateSceneBuilder(builder);'):
            continue
        # declarations
        m = re.match(r'(\s*)(?:final )?([\w<>\[\]]+) (\w+) = (.*)$', l)
        if m and m.group(2) not in ('return',) and not s.startswith('scene.'):
            ind, typ, var, rest = m.groups()
            if typ == 'Selection':
                sel_vars.add(var)
            if typ == 'ItemStack':
                stack_vars.add(var)
            l = f'{ind}let {var} = {rest}'
            if typ.startswith('ElementLink'):
                pass
        # reassignment of a selection or link stays as is (needs `let mut` by hand)
        # util conversions
        l = l.replace('util.select().everywhere()', 'util.everywhere()')
        l = re.sub(r'util\.select\(\)\.position\((\w+)\)', r'util.position_at(\1)', l)
        l = re.sub(r'util\.select\(\)\.position\(([^(),]+\([^()]*\))\)', r'util.position_at(\1)', l)
        l = l.replace('util.select().position(', 'util.position(')
        l = re.sub(r'util\.select\(\)\.fromTo\((\w+), (\w+)\)', r'util.from_to_at(\1, \2)', l)
        l = l.replace('util.select().fromTo(', 'util.from_to(')
        l = l.replace('util.select().layersFrom(', 'util.layers_from(')
        l = l.replace('util.select().layers(', 'util.layers(')
        l = l.replace('util.select().layer(', 'util.layer(')
        l = l.replace('util.select().column(', 'util.column(')
        l = l.replace('util.select().cuboid(', 'util.cuboid(')
        l = l.replace('util.grid().at(', 'util.at(')
        l = l.replace('util.grid().zero()', 'util.zero()')
        l = re.sub(r'util\.vector\(\)\.topOf\((\d+), ', r'util.top_of_xyz(\1, ', l)
        l = re.sub(r'util\.vector\(\)\.centerOf\((\d+), ', r'util.center_of_xyz(\1, ', l)
        l = l.replace('util.vector().topOf(', 'util.top_of(')
        l = l.replace('util.vector().centerOf(', 'util.center_of(')
        l = l.replace('util.vector().blockSurface(', 'util.block_surface(')
        l = l.replace('util.vector().of(', 'util.of(')
        l = re.sub(r'new BlockPos\(([^()]*)\)', r'[\1]', l)
        l = re.sub(r'new Vec3i\(([^()]*)\)', r'[\1]', l)
        l = re.sub(r'new Vec3\(([^()]*)\)', r'[\1]', l)
        # block state properties
        def prop(m):
            key = m.group(1).lower()
            val = m.group(2)
            mm = re.match(r'(?:Axis|Direction|Direction\.Axis)\.([A-Z]+)$', val)
            if mm: val = '"' + mm.group(1).lower() + '"'
            mm = re.match(r'\w+\.(\w+)$', val)
            if mm and not val.startswith('"'): val = '"' + mm.group(1).lower() + '"'
            return f'.with("{key}", {val})'
        for _ in range(4):
            l = re.sub(r'\.setValue\(\w+\.(\w+), ([\w.]+|"[^"]*")\)', prop, l)
        l = re.sub(r'AllBlocks\.(\w+)\.get\(\)\.defaultBlockState\(\)', lambda m: f'State::new("create:{const_id(m.group(1))}")', l)
        l = re.sub(r'AllBlocks\.(\w+)\.getDefaultState\(\)', lambda m: f'State::new("create:{const_id(m.group(1))}")', l)
        l = re.sub(r'(\w+)\.getDefaultState\(\)', r'State::new(\1)', l)
        l = re.sub(r'AllBlocks\.(\w+)\b(?!\.)', lambda m: f'"create:{const_id(m.group(1))}"', l)
        l = re.sub(r'new ItemStack\(Items\.(\w+), (\d+)\)', lambda m: f'items("minecraft:{const_id(m.group(1))}", {m.group(2)})', l)
        l = re.sub(r'new ItemStack\(AllItems\.(\w+)(?:\.get\(\))?, (\d+)\)', lambda m: f'items("create:{const_id(m.group(1))}", {m.group(2)})', l)
        l = re.sub(r'new ItemStack\(AllItems\.(\w+)(?:\.get\(\))?\)', lambda m: f'item("create:{const_id(m.group(1))}")', l)
        l = re.sub(r'new ItemStack\(AllBlocks\.(\w+)(?:\.get\(\))?\)', lambda m: f'item("create:{const_id(m.group(1))}")', l)
        l = l.replace('new Object()', 'new_slot()')
        l = re.sub(r'\b(\w) -> -\1\b', r'|\1| -\1', l)
        l = re.sub(r'\b(\w) -> \1\.setValue', r'|\1| *\1 = \1.clone().setValue', l)
        l = re.sub(r'new AABB\((\w+)\)', r'Aabb::of(\1)', l)
        l = re.sub(r'Direction\.([A-Z]+)', lambda m: 'Dir::' + DIRS[m.group(1)], l)
        l = re.sub(r'PonderPalette\.([A-Z]+)', lambda m: 'Palette::' + m.group(1).capitalize(), l)
        l = re.sub(r'Pointing\.([A-Z]+)', lambda m: 'Pointing::' + m.group(1).capitalize(), l)
        # items
        l = re.sub(r'new ItemStack\(Items\.(\w+)\)', lambda m: f'item("minecraft:{const_id(m.group(1))}")', l)
        l = re.sub(r'new ItemStack\(Blocks\.(\w+)\)', lambda m: f'item("minecraft:{const_id(m.group(1))}")', l)
        l = re.sub(r'new ItemStack\(AllBlocks\.(\w+)\.get\(\)\)', lambda m: f'item("create:{const_id(m.group(1))}")', l)
        l = re.sub(r'(?:AllItems|AllBlocks)\.(\w+)\.asStack\(\)', lambda m: f'item("create:{const_id(m.group(1))}")', l)
        l = re.sub(r'\(BlockState\)', '', l)
        l = re.sub(r'AllBlocks\.(\w+)\.getDefaultState\(\)', lambda m: f'State::new("create:{const_id(m.group(1))}")', l)
        l = re.sub(r'Blocks\.(\w+)\.defaultBlockState\(\)', lambda m: f'State::new("minecraft:{const_id(m.group(1))}")', l)
        # for loops
        m = re.match(r'(\s*)for \(int (\w+) = ([^;]+); \2 (<=|<|>=|>) ([^;]+); \2(\+\+|--)\) \{$', l)
        if m:
            ind, v, a, op, b, inc = m.groups()
            if op == '<=': rng = f'{a}..={b}'
            elif op == '<': rng = f'{a}..{b}'
            elif op == '>=': rng = f'({b}..={a}).rev()'
            else: rng = f'(({b}) + 1..={a}).rev()'
            l = f'{ind}for {v} in {rng} {{'
        # floats
        l = re.sub(r'(\d+\.\d+)F\b', r'\1', l)
        l = re.sub(r'(\d+)F\b', r'\1.0', l)
        # BlockPos helpers: x.above() / x.below(2) / x.east(...)
        for d in ['above', 'below', 'north', 'south', 'east', 'west']:
            D = {'above': 'Up', 'below': 'Down'}.get(d, d.capitalize())
            for _ in range(3):
                l = re.sub(r'(\b[a-zA-Z_][\w]*(?:\[[^\]]*\])?(?:\([^()]*\))?)\.' + d + r'\(\)', rf'offset(\1, Dir::{D}, 1)', l)
                l = re.sub(r'(\b[a-zA-Z_][\w]*(?:\([^()]*\))?)\.' + d + r'\((\d+)\)', rf'offset(\1, Dir::{D}, \2)', l)
        l = re.sub(r'(\w+)\.relative\(([^()]*)\)', r'offset(\1, \2, 1)', l)
        # camelCase method names after scene.xxx().
        def sn(m):
            return '.' + snake(m.group(1)) + '('
        l = re.sub(r'\.([a-z][a-zA-Z0-9]*)\(', sn, l)
        l = l.replace('.while_c_t_r_l(', '.while_ctrl(')
        # clone selection / stack vars used as arguments
        for v in sel_vars | stack_vars:
            l = re.sub(r'(?<![\w.])' + v + r'(?=\s*[,)])', v + '.clone()', l)
            l = re.sub(r'(?<![\w.])' + v + r'\.(add|substract)\(', v + r'.clone().\1(', l)
        l = re.sub(r'\b(\w) -> \1\.with\(', r'|\1| *\1 = \1.clone().with(', l)
        l = re.sub(r'\b(\w) -> ', r'|\1| ', l)
        l = re.sub(r', \w+\.class, nbt -> nbt\.put_(int|boolean|float)\(', lambda m: ', |nbt| put_' + {'boolean':'bool'}.get(m.group(1), m.group(1)) + '(nbt, ', l)
        l = re.sub(r', \w+\.class, nbt -> NBTHelper\.write_enum\(nbt, ("\w+"), [\w.]*\.(\w+)\)', lambda m: f', |nbt| put_string(nbt, {m.group(1)}, "{m.group(2)}")', l)
        l = l.replace('modify_entities(ItemEntity.class, Entity::discard)', 'discard_items()')
        l = re.sub(r'new AABB\(', 'Aabb::new(', l)
        l = re.sub(r'modify_block_entity\((\w+), \w+, pte -> pte\.get_pressing_behaviour\(\)\.start\(PressingBehaviour\.Mode\.(\w+)\)\)', lambda m: f'press_start({m.group(1)}, PressMode::{m.group(2).capitalize()})', l)
        l = re.sub(r'modify_block_entity\(\w+, \w+, pte -> pte\.get_pressing_behaviour\(\)\.make_pressing_particle_effect\((.*)\)\)$', r'press_particles(\1)', l)
        l = re.sub(r'modify_block_entity\(\w+, \w+, pte -> pte\.get_pressing_behaviour\(\)\.make_compacting_particle_effect\((.*)\)\);$', r'compacting_particles(\1);', l)
        l = re.sub(r'modify_block_entity\((\w+), \w+, pte -> pte\.start_processing_basin\(\)\)', r'mixer_start(\1, MIXER_BOTTOM)', l)
        l = re.sub(r'modify_block_entity\((\w+), MillstoneBlockEntity\.class, ms -> ms\.inputInv\.set_stack_in_slot\(0, ItemStack\.EMPTY\)\)', r'millstone_input(\1, None)', l)
        l = re.sub(r'modify_block_entity\((\w+), MillstoneBlockEntity\.class, ms -> ms\.inputInv\.set_stack_in_slot\(0, (.*)\)\);', r'millstone_input(\1, Some(\2));', l)
        l = re.sub(r'modify_block_entity\((\w+), WaterWheelBlockEntity\.class, be -> be\.apply_material_if_valid\((.*)\)\);', r'water_wheel_material(\1, \2);', l)
        l = re.sub(r'modify_entity\((\w+), Entity::discard\)', r'discard_entity(\1)', l)
        l = re.sub(r'modify_entities\((\w+)\.class, Entity::discard\)', lambda m: f'discard_mobs("minecraft:{snake(m.group(1))}")', l)
        l = re.sub(r'particle_emitter_within_block_space\(new ItemParticleOption\(ParticleTypes\.ITEM, (.*?)\), ', r'item_emitter_within_block_space(\1, ', l)
        for _ in range(2):
            l = re.sub(r'(\b[\w.]+(?:\((?:[^()]|\([^()]*\))*\))?)\.add\(([^(),]+, [^(),]+, [^(),]+)\)', r'vadd(\1, [\2])', l)
        res.append(l)
    body = '\n'.join(res)
    body = re.sub(r'scene\.world\(\)\s*\.modify_block_entity_nbt\(\s*util\.position_at\((\w+)\),\s*BasinBlockEntity\.class,\s*nbt -> nbt\.put\(\s*"VisualizedItems",\s*NBTHelper\.write_compound_list\(\s*ImmutableList\.of\(IntAttached\.with\(1, (\w+)\.clone\(\)\)\),.*?\n\s*\)\n\s*\)\n\s*\);', r'scene.world().visualize_basin_output(\1, \2.clone());', body, flags=re.S)
    body = re.sub(r'scene\.world\(\)\s*\.modify_block_entity_nbt\(\s*([^\n]*?),\s*teType,\s*nbt -> nbt\.put\("HeldItem", (.*?)\.save_optional\(scene\.world\(\)\.get_holder_lookup_provider\(\)\)\)\s*\);', r'scene.world().set_deployer_held(\1, \2);', body, flags=re.S)
    body = re.sub(r'\n\s*let (type|teType) = \w+\.class;', '', body)
    res = body.split('\n')
    rust = f'pub fn {snake(name)}(scene: &mut SceneBuilder<\'_>, util: &Util) {{\n' + '\n'.join(res) + '\n}\n'
    out.append(rust)

print('\n'.join(out))

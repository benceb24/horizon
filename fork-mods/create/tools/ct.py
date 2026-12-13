"""Create's connected textures as OptiFine CTM rules the engine reads (`horizon-optifine` `ctm`).

Create joins faces with its own `ConnectedTextureBehaviour`: a block's behaviour picks a sheet
(`CTSpriteShiftEntry`, `AllSpriteShifts`) for a face, builds a context of which of its eight
neighbours join (`buildContext`, in the face's own up/right directions), and a sheet type
(`AllCTTypes`) turns the context into a tile of the sheet. The engine's `method=ctm` instead picks
one of 47 tiles from the neighbours in the face's cube directions (`ctm::connect::TEMPLATE`).

This file turns each sheet into `ctm` rules: for every one of the 47 neighbour sets it works out the
context Create would build for that face (its directions, flips and corner rule), asks the sheet type
for the tile, and lists that tile of the sheet. Tiles are cut from the sheet into
`assets/create/optifine/ctm/<rule>/<i>.png` (the sheet's own order) and each `.properties` file names
them, one file per group of faces that share a tile list. Create draws a picked tile with the quad's
own UVs, as OptiFine does, so the tiles need no turning.

How each block joins (`connectsTo`) maps onto the rule's `connect`, `horizon.connectBlocks` and
`innerSeams` (Create's `isBeingBlocked`). Joins that need block-entity data (a tank's or vault's
multiblock) join the same block or state instead.

Run by `prepare.py` through `decl/p2.py` (`post_prepare`), after the jar's textures are copied.
"""
import struct
import zlib
from pathlib import Path

# --- PNG, enough for Create's textures (8-bit or palette, no interlace). ---


def read_png(path):
    """(width, height, rows of RGBA tuples)."""
    data = Path(path).read_bytes()
    assert data[:8] == b'\x89PNG\r\n\x1a\n', path
    pos, idat, palette, trns = 8, b'', None, None
    while pos < len(data):
        n, kind = struct.unpack('>I4s', data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        pos += 12 + n
        if kind == b'IHDR':
            w, h, depth, ctype, _, _, interlace = struct.unpack('>IIBBBBB', body)
            assert not interlace and depth <= 8, f'{path}: interlaced or 16-bit'
        elif kind == b'PLTE':
            palette = [tuple(body[i:i + 3]) for i in range(0, len(body), 3)]
        elif kind == b'tRNS':
            trns = body
        elif kind == b'IDAT':
            idat += body
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ctype]
    bpp = max(1, channels * depth // 8)
    stride = (w * channels * depth + 7) // 8
    raw = zlib.decompress(idat)
    rows, prev, i = [], bytearray(stride), 0
    for _ in range(h):
        f = raw[i]
        line = bytearray(raw[i + 1:i + 1 + stride])
        i += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        if depth < 8:
            per = 8 // depth
            vals = [(line[k // per] >> (8 - depth * (k % per + 1))) & ((1 << depth) - 1) for k in range(w)]
        else:
            vals = list(line)
        px = []
        for k in range(w):
            if ctype == 3:
                v = vals[k]
                alpha = trns[v] if trns and v < len(trns) else 255
                px.append(palette[v] + (alpha,))
            elif ctype == 0:
                g = vals[k] * 255 // ((1 << depth) - 1)
                px.append((g, g, g, 255))
            elif ctype == 4:
                g, a = vals[2 * k], vals[2 * k + 1]
                px.append((g, g, g, a))
            elif ctype == 2:
                r, g, b = vals[3 * k:3 * k + 3]
                px.append((r, g, b, 255))
            else:
                px.append(tuple(vals[4 * k:4 * k + 4]))
        rows.append(px)
    return w, h, rows


def write_png(path, rows):
    h, w = len(rows), len(rows[0])
    raw = b''.join(b'\x00' + bytes(c for p in row for c in p) for row in rows)

    def chunk(kind, body):
        return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body) & 0xffffffff)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0))
                     + chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b''))


# --- Directions. ---

UP, DOWN = (0, 1, 0), (0, -1, 0)
NORTH, SOUTH = (0, 0, -1), (0, 0, 1)
WEST, EAST = (-1, 0, 0), (1, 0, 0)
FACES = {'down': DOWN, 'up': UP, 'north': NORTH, 'south': SOUTH, 'west': WEST, 'east': EAST}
AXES = {'x': 0, 'y': 1, 'z': 2}


def neg(v):
    return tuple(-c for c in v)


def add(*vs):
    return tuple(sum(c) for c in zip(*vs))


def axis_of(v):
    return 'xyz'[[abs(c) for c in v].index(1)]


def positive(v):
    return sum(v) > 0


def clockwise(v):
    """`Direction.getClockWise()` about Y: north, east, south, west."""
    order = [NORTH, EAST, SOUTH, WEST]
    return order[(order.index(v) + 1) % 4]


def along(axis, pos=True):
    v = [0, 0, 0]
    v[AXES[axis]] = 1 if pos else -1
    return tuple(v)


# The engine's directions of a face on a cube (`Axes::cube`): right, up.
ENGINE = {DOWN: (EAST, SOUTH), UP: (EAST, NORTH), NORTH: (WEST, UP), SOUTH: (EAST, UP), WEST: (SOUTH, UP),
          EAST: (NORTH, UP)}

# Neighbour bits (`ctm::connect`): U UR R DR D DL L UL.
U, UR, R, DR, D, DL, L, UL = 1, 2, 4, 8, 16, 32, 64, 128
TEMPLATE = [
    0, R, R | L, L, R | D, D | L, U | R | D, R | D | L, U | UR | R | D | L, U | R | DR | D | L,
    U | R | D | DL | L | UL, U | UR | R | D | L | UL, D, R | DR | D, R | DR | D | DL | L, D | DL | L, U | R, U | L,
    U | R | L, U | D | L, U | R | D | L | UL, U | R | D | DL | L, U | R | DR | D | DL | L, U | UR | R | DR | D | L,
    U | D, U | UR | R | DR | D, U | UR | R | DR | D | DL | L | UL, U | D | DL | L | UL, U | R | DR | D,
    R | D | DL | L, U | UR | R | D, R | DR | D | L, U | UR | R | D | DL | L | UL, U | UR | R | DR | D | L | UL,
    U | UR | R | D | DL | L, U | R | DR | D | L | UL, U, U | UR | R, U | UR | R | L | UL, U | L | UL, U | UR | R | L,
    U | D | L | UL, U | R | L | UL, U | D | DL | L, U | R | DR | D | DL | L | UL, U | UR | R | DR | D | DL | L,
    U | R | D | L,
]


def engine_offsets(face):
    r, u = ENGINE[face]
    l, d = neg(r), neg(u)
    return {U: u, UR: add(u, r), R: r, DR: add(d, r), D: d, DL: add(d, l), L: l, UL: add(u, l)}


# --- Create's context and sheet types. ---


class Dirs:
    """`ConnectedTextureBehaviour`'s face directions; subclasses mirror a behaviour's overrides."""

    def __init__(self, state=None):
        self.state = state or {}

    def up(self, face):
        return UP if axis_of(face) != 'y' else NORTH

    def right(self, face):
        return SOUTH if axis_of(face) == 'x' else WEST

    def reverse(self, face):
        return False

    def reverse_h(self, face):
        return self.reverse(face)

    def reverse_v(self, face):
        return self.reverse(face)

    def context(self, face, joined):
        """`buildContext` with `joined(offset)` for `testConnection`."""
        h, v = self.right(face), self.up(face)
        if positive(face):
            h = neg(h)
        if face == DOWN:
            v, h = neg(v), neg(h)
        sh = -1 if self.reverse_h(face) else 1
        sv = -1 if self.reverse_v(face) else 1
        hs = tuple(c * sh for c in h)
        vs = tuple(c * sv for c in v)
        c = {'up': joined(vs), 'down': joined(neg(vs)), 'left': joined(neg(hs)), 'right': joined(hs)}
        c['topLeft'] = c['up'] and c['left'] and joined(add(neg(hs), vs))
        c['topRight'] = c['up'] and c['right'] and joined(add(hs, vs))
        c['bottomLeft'] = c['down'] and c['left'] and joined(add(neg(hs), neg(vs)))
        c['bottomRight'] = c['down'] and c['right'] and joined(add(hs, neg(vs)))
        return c


class PaneDirs(Dirs):
    """`GlassPaneCTBehaviour`: mirrored on negative faces."""

    def reverse_h(self, face):
        return not positive(face)


class VaultDirs(Dirs):
    """`ItemVaultCTBehaviour` (`state['axis']`)."""

    def up(self, face):
        axis = self.state['axis']
        along_x = axis == 'x'
        if axis_of(face) == 'y' and along_x:
            return clockwise(super().up(face))
        if axis_of(face) != axis and axis_of(face) != 'y':
            return along(axis, along_x)
        return super().up(face)

    def right(self, face):
        axis = self.state['axis']
        if axis_of(face) == 'y' and axis == 'x':
            return clockwise(super().right(face))
        if axis_of(face) != axis and axis_of(face) != 'y':
            return UP if positive(face) else DOWN
        return super().right(face)


class ChassisDirs(Dirs):
    """`LinearChassisBlock.ChassisCTBehaviour` (`state['axis']`)."""

    def up(self, face):
        axis = self.state['axis']
        return super().up(face) if axis_of(face) == axis else along(axis)

    def right(self, face):
        axis = self.state['axis']
        if axis != axis_of(face) and axis != 'y':
            if axis_of(face) != 'y':
                return DOWN
            return NORTH if axis == 'x' else EAST
        return super().right(face)

    def reverse(self, face):
        axis = self.state['axis']
        end = axis_of(face) == axis
        if end and axis != 'y' and positive(face):
            return True
        return not end and axis != 'y' and face == DOWN

    def reverse_h(self, face):
        axis = self.state['axis']
        if axis_of(face) != axis and axis == 'x' and axis_of(face) != 'y':
            return True
        return self.reverse(face)


def horizontal(c):
    return (1 if c['right'] else 0) + (2 if c['left'] else 0)


def horizontal_kryppers(c):
    if not c['right'] and not c['left']:
        return 0
    return 3 if not c['right'] else 2 if not c['left'] else 1


def vertical(c):
    return (1 if c['up'] else 0) + (2 if c['down'] else 0)


def omnidirectional(c):
    tx = ty = 0
    borders = sum(not c[k] for k in ('up', 'down', 'left', 'right'))
    tx += c['up'] + 2 * c['down']
    ty += c['left'] + 2 * c['right']
    if borders == 0:
        tx += c['topRight'] + 2 * c['topLeft']
        ty += 2 * c['bottomRight'] + c['bottomLeft']
    if borders == 1:
        if not c['right'] and (c['topLeft'] or c['bottomLeft']):
            ty, tx = 4, -1 + c['bottomLeft'] + 2 * c['topLeft']
        if not c['left'] and (c['topRight'] or c['bottomRight']):
            ty, tx = 5, -1 + c['bottomRight'] + 2 * c['topRight']
        if not c['down'] and (c['topLeft'] or c['topRight']):
            ty, tx = 6, -1 + c['topLeft'] + 2 * c['topRight']
        if not c['up'] and (c['bottomLeft'] or c['bottomRight']):
            ty, tx = 7, -1 + c['bottomLeft'] + 2 * c['bottomRight']
    if borders == 2 and ((c['up'] and c['left'] and c['topLeft']) or (c['down'] and c['left'] and c['bottomLeft'])
                         or (c['up'] and c['right'] and c['topRight'])
                         or (c['down'] and c['right'] and c['bottomRight'])):
        tx += 3
    return tx + 8 * ty


def rectangle(c):
    x = 2 if c['left'] and c['right'] else 3 if c['left'] else 1 if c['right'] else 0
    y = 1 if c['up'] and c['down'] else 2 if c['up'] else 0 if c['down'] else 3
    return x + y * 4


# (sheet size, tile of a context): `AllCTTypes`.
TYPES = {
    'horizontal': (2, horizontal),
    'horizontal_kryppers': (2, horizontal_kryppers),
    'vertical': (2, vertical),
    'omni': (8, omnidirectional),
    'rectangle': (4, rectangle),
}


def tile_list(kind, face, dirs):
    """The sheet tile for each of the 47 `ctm` tiles of `face`."""
    _, index = TYPES[kind]
    offsets = engine_offsets(face)
    out = []
    for mask in TEMPLATE:
        joined_set = {offsets[bit] for bit in offsets if mask & bit}
        out.append(index(dirs.context(face, lambda o: o in joined_set)))
    return out


# --- The rules. ---


class Rule:
    """One sheet on some faces of some blocks.

    `tile`: the face sprite it replaces (`create:block/...`, Create's `getOriginal`); `sheet`: the
    `_connected` texture under `textures/block/`; `blocks`: OptiFine `matchBlocks` entries (none: any
    block showing `tile`); `connect`: 'block', 'state', 'tile' or a list of block entries for
    `horizon.connectBlocks`; `seams`: `innerSeams` (Create's `isBeingBlocked`).
    """

    def __init__(self, name, tile, sheet, kind, blocks=(), faces=tuple(FACES), connect='block', seams=False,
                 dirs=Dirs()):
        self.name, self.tile, self.sheet, self.kind = name, tile, sheet, kind
        self.blocks, self.faces, self.connect, self.seams, self.dirs = list(blocks), faces, connect, seams, dirs


SIDES = ('north', 'south', 'west', 'east')
TOPS = ('up', 'down')
WOODS = ['oak', 'spruce', 'birch', 'jungle', 'acacia', 'dark_oak', 'mangrove', 'crimson', 'warped', 'cherry', 'bamboo']
# `CasingConnectivity`: the blocks that show each casing joined (`EncasedCTBehaviour`,
# `EncasedCogCTBehaviour`); they join wherever a side shows the same casing.
CASINGS = {
    'andesite': ['andesite_casing', 'andesite_encased_shaft', 'andesite_encased_cogwheel',
                 'andesite_encased_large_cogwheel', 'gearbox'],
    'brass': ['brass_casing', 'brass_encased_shaft', 'brass_encased_cogwheel', 'brass_encased_large_cogwheel'],
    'copper': ['copper_casing', 'encased_fluid_pipe'],
    'shadow_steel': ['shadow_steel_casing'],
    'refined_radiance': ['refined_radiance_casing'],
}


def rules():
    out = []
    for casing, blocks in CASINGS.items():
        out.append(Rule(f'{casing}_casing', f'{casing}_casing', f'{casing}_casing_connected', 'omni',
                        blocks=[f'create:{b}' for b in blocks], connect='tile', seams=True))
    # `layeredCasing`: `HorizontalCTBehaviour(side, top)`.
    out.append(Rule('railway_casing_side', 'railway_casing_side', 'railway_casing_side_connected', 'omni',
                    blocks=['create:railway_casing'], faces=SIDES, seams=True))
    out.append(Rule('railway_casing', 'railway_casing', 'railway_casing_connected', 'omni',
                    blocks=['create:railway_casing'], faces=TOPS, seams=True))
    out.append(Rule('creative_casing', 'creative_casing', 'creative_casing_connected', 'rectangle',
                    blocks=['create:creative_casing'], seams=True))
    # Palettes: framed glass and windows (`AllPaletteBlocks`, `WindowGen`).
    glass = 'palettes/framed_glass'
    out.append(Rule('framed_glass', glass, f'{glass}_connected', 'omni', blocks=['create:framed_glass'], seams=True))
    out.append(Rule('horizontal_framed_glass', glass, 'palettes/horizontal_framed_glass_connected',
                    'horizontal_kryppers', blocks=['create:horizontal_framed_glass'], faces=SIDES, seams=True))
    out.append(Rule('horizontal_framed_glass_top', glass, f'{glass}_connected', 'omni',
                    blocks=['create:horizontal_framed_glass'], faces=TOPS, seams=True))
    out.append(Rule('vertical_framed_glass', glass, 'palettes/vertical_framed_glass_connected', 'vertical',
                    blocks=['create:vertical_framed_glass'], faces=SIDES, seams=True))
    panes = [('framed_glass', glass, 'omni', f'{glass}_connected'),
             ('horizontal_framed_glass', glass, 'horizontal_kryppers', 'palettes/horizontal_framed_glass_connected'),
             ('vertical_framed_glass', glass, 'vertical', 'palettes/vertical_framed_glass_connected')]
    windows = [(f'{w}_window', f'palettes/{w}_window', 'vertical') for w in WOODS]
    windows += [('ornate_iron_window', 'palettes/ornate_iron_window', 'vertical'),
                ('industrial_iron_window', 'palettes/industrial_iron_window', 'rectangle')]
    for block, tile, kind in windows:
        out.append(Rule(block, tile, f'{tile}_connected', kind, blocks=[f'create:{block}'], faces=SIDES, seams=True))
        panes.append((block, tile, kind, f'{tile}_connected'))
    # `WeatheredIronWindowCTBehaviour` picks one of four sheets at random per face; the first here.
    tile = 'palettes/weathered_iron_window'
    out.append(Rule('weathered_iron_window', tile, f'{tile}_1_connected', 'rectangle',
                    blocks=['create:weathered_iron_window'], faces=SIDES))
    panes.append(('weathered_iron_window', tile, 'rectangle', f'{tile}_1_connected'))
    for block, tile, kind, sheet in panes:
        # `GlassPaneCTBehaviour`: the same pane only, never blocked.
        out.append(Rule(f'{block}_pane', tile, sheet, kind, blocks=[f'create:{block}_pane'], dirs=PaneDirs()))
    # Tanks (`FluidTankModel`, `FluidTankCTBehaviour`): side, lid and inner sheets.
    for block, side, top, inner in [('fluid_tank', 'fluid_tank', 'fluid_tank_top', 'fluid_tank_inner'),
                                    ('creative_fluid_tank', 'creative_fluid_tank', 'creative_casing',
                                     'creative_casing')]:
        out.append(Rule(f'{block}_side', side, f'{side}_connected', 'rectangle', blocks=[f'create:{block}'],
                        faces=SIDES))
        out.append(Rule(f'{block}_top', top, f'{top}_connected', 'rectangle', blocks=[f'create:{block}'], faces=TOPS))
        if inner != top:
            out.append(Rule(f'{block}_inner', inner, f'{inner}_connected', 'rectangle', blocks=[f'create:{block}'],
                            faces=TOPS))
    # Vaults (`ItemVaultCTBehaviour`): a sheet per face kind, medium or large by `large`.
    for axis in 'xz':
        for large in ('false', 'true'):
            size = 'large' if large == 'true' else 'medium'
            state = f'create:item_vault:axis={axis}:large={large}'
            dirs = VaultDirs({'axis': axis})
            for part, faces in [('front', tuple(f for f in FACES if axis_of(FACES[f]) == axis)), ('top', ('up',)),
                                ('bottom', ('down',)),
                                ('side', tuple(f for f in SIDES if axis_of(FACES[f]) != axis))]:
                out.append(Rule(f'item_vault_{part}_{axis}_{size}', f'vault/vault_{part}_small',
                                f'vault/vault_{part}_{size}', 'rectangle', blocks=[state], faces=faces,
                                connect='state', dirs=dirs))
    # Chassis (`ChassisCTBehaviour`): sides join the same kind on the same axis; ends the same block
    # on the same axis, unless blocked.
    for block, side in [('linear_chassis', 'linear_chassis_side'),
                        ('secondary_linear_chassis', 'secondary_linear_chassis_side')]:
        for axis in 'xyz':
            state = f'create:{block}:axis={axis}'
            dirs = ChassisDirs({'axis': axis})
            ends = tuple(f for f in FACES if axis_of(FACES[f]) == axis)
            sides = tuple(f for f in FACES if axis_of(FACES[f]) != axis)
            out.append(Rule(f'{block}_side_{axis}', side, f'{side}_connected', 'omni', blocks=[state], faces=sides,
                            connect=[state], dirs=dirs))
            for end in ('linear_chassis_end', 'linear_chassis_end_sticky'):
                out.append(Rule(f'{block}_{end[len("linear_chassis_"):]}_{axis}', end, f'{end}_connected', 'omni',
                                blocks=[state], faces=ends, connect=[state], seams=True, dirs=dirs))
    # Girders (`GirderCTBehaviour`): a bare pole's sides join bare poles.
    pole = 'create:metal_girder:x=false:z=false'
    out.append(Rule('metal_girder_pole', 'girder_pole_side', 'girder_pole_side_connected', 'vertical',
                    blocks=[pole], faces=SIDES, connect=[pole]))
    # Metal scaffolding (`MetalScaffoldingCTBehaviour`): joins only with `bottom` on both, blocked only
    # on the top and bottom.
    for metal in ('andesite', 'brass', 'copper'):
        state = f'create:{metal}_scaffolding:bottom=true'
        out.append(Rule(f'{metal}_scaffolding', f'scaffold/{metal}_scaffold', f'scaffold/{metal}_scaffold_connected',
                        'horizontal', blocks=[state], faces=SIDES, connect=[state]))
        out.append(Rule(f'{metal}_scaffolding_inside', f'scaffold/{metal}_scaffold_inside',
                        f'scaffold/{metal}_scaffold_inside_connected', 'horizontal', blocks=[state], faces=SIDES,
                        connect=[state]))
        out.append(Rule(f'{metal}_scaffolding_top', f'{metal}_casing', f'{metal}_casing_connected', 'omni',
                        blocks=[state], faces=TOPS, connect=[state], seams=True))
    return out


def write(assets, log=print):
    """Cuts the sheets and writes the rules under `assets/create/optifine/ctm/`. Rules whose sheet
    is missing are skipped (with a line in the log)."""
    textures = assets / 'create' / 'textures' / 'block'
    root = assets / 'create' / 'optifine' / 'ctm'
    written = 0
    for rule in rules():
        sheet = textures / f'{rule.sheet}.png'
        if not sheet.exists() or not (textures / f'{rule.tile}.png').exists():
            log(f'  ct {rule.name}: no {rule.sheet}.png or {rule.tile}.png, skipped')
            continue
        size, _ = TYPES[rule.kind]
        w, h, px = read_png(sheet)
        t = w // size
        folder = root / rule.name
        for i in range(size * size):
            cx, cy = i % size, i // size
            write_png(folder / f'{i}.png', [row[cx * t:(cx + 1) * t] for row in px[cy * t:(cy + 1) * t]])
        groups = {}
        for face in rule.faces:
            key = tuple(tile_list(rule.kind, FACES[face], rule.dirs))
            groups.setdefault(key, []).append(face)
        for n, (tiles, faces) in enumerate(groups.items()):
            lines = ['method=ctm', f'matchTiles=create:block/{rule.tile}', f'tiles={" ".join(map(str, tiles))}',
                     f'faces={" ".join(faces)}']
            if rule.blocks:
                lines.append(f'matchBlocks={" ".join(rule.blocks)}')
            if isinstance(rule.connect, list):
                lines.append(f'horizon.connectBlocks={" ".join(rule.connect)}')
            else:
                lines.append(f'connect={rule.connect}')
            if rule.seams:
                lines.append('innerSeams=true')
            (folder / f'{rule.name}_{n}.properties').write_text('\n'.join(lines) + '\n')
            written += 1
    log(f'ct: wrote {written} connected-texture rules')
    return written


if __name__ == '__main__':
    import sys
    write(Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / 'assets')

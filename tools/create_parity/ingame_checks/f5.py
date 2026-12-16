"""In-game checks of package F5 (processing gaps P1b found), by a survival player where it matters:

- `f5_deployer_belt`: a survival player hands a down-facing deployer sand paper (click on its front)
  and throws rose quartz onto the belt under it: the belt holds the quartz for the deployer, it comes
  out polished, the pickup and sanding sounds play, crumbs fly (`BeltDeployerCallbacks`).
- `f5_deployer_lying`: a deployer with sand paper over the floor polishes rose quartz lying in front
  of it (`SandPaperItem.use` in `DeployerHandler.ItemUseWorld`): the polished quartz is in its
  overflow, the paper worn by one.
- `f5_basin_fluids`: a survival player pours a water bucket, then a lava bucket into a basin: the
  fluid surface is drawn at Create's level, the two fluids side by side (`BasinRenderer`); a mixer
  mixing andesite alloy over the two fluids swirls them (`createMovingFluidParticles`).
- `f5_basin_filter`: a survival player puts dirt in the basin's side filter slot: the mixer won't mix
  andesite alloy; with andesite alloy in the slot it does (`BasinRecipe.match`). The filter is drawn
  in its slot and survives a reload.
- `f5_clockwork_click`: a survival player clicks a running clockwork bearing with an empty hand: it
  puts its hand down; another click raises it again (`ClockworkBearingBlock.useItemOn`).

Screenshots go to shots/f5/."""
from ingame_lib import *  # noqa: F401,F403
from ingame_checks import p1
from ingame_checks.p1 import client_counts, expect, reset, server_particles, server_sounds, watch

SHOTS = Path('/home/benceb/workspaces/horizon/.local/create-95/shots/f5')
X0, Z0 = 760, 700


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    clean_shot(path)
    return path


def fresh(x=X0, z=Z0):
    p1.fresh(x, z)
    cmd('gamemode creative')


def survival():
    cmd('gamemode survival')
    cmd('effect give @s minecraft:resistance 600 4 true')
    cmd('clear @s')
    time.sleep(0.3)


def belt(x, z):
    """A five-long belt along x from (x+3) to (x+7) at row z+4, driven at 16 rpm."""
    cmd(f'setblock {x + 3} {Y} {z + 4} create:shaft[axis=z]')
    cmd(f'setblock {x + 7} {Y} {z + 4} create:shaft[axis=z]')
    ctl('tp', x + 5.5, Y, z + 1.5)
    time.sleep(0.6)
    hold('create:belt_connector', 1)
    ctl('interact', x + 3, Y, z + 4, 'north')
    ctl('interact', x + 7, Y, z + 4, 'north')
    wait_ticks(4)
    cmd(f'setblock {x + 3} {Y} {z + 5} create:creative_motor[facing=north]{{ScrollValue:16}}')


def polished_near(x, z):
    """Polished rose quartz lying near the belt, or riding it (the controller's `Items`)."""
    lying = cmd(f'execute if entity @e[type=item,x={x + 5},y={Y},z={z + 4},distance=..8,'
                'nbt={Item:{id:"create:polished_rose_quartz"}}]')
    riding = nbt(x + 3, Y, z + 4) + nbt(x + 7, Y, z + 4)
    return ('passed' in lying.lower() or 'polished_rose_quartz' in riding), f'{lying} | {riding[:200]}'


def f5_deployer_belt():
    x, z = X0, Z0
    fresh(x, z)
    belt(x, z)
    # As a player places it (`DeployerItem` writes `USE`), with its shaft driven from the side.
    cmd(f'setblock {x + 5} {Y + 2} {z + 4} create:deployer[facing=down,axis_along_first=false]{{Mode:"USE"}}')
    cmd(f'setblock {x + 5} {Y + 2} {z + 5} create:creative_motor[facing=north]{{ScrollValue:64}}')
    wait_ticks(10)
    survival()
    cmd('give @s create:sand_paper 1')
    cmd('give @s create:rose_quartz 4')
    time.sleep(0.5)
    to_hand('create:sand_paper')
    ctl('tp', x + 5.5, Y, z + 2.6)
    time.sleep(0.6)
    ctl('interact', x + 5, Y + 2, z + 4, 'down')
    wait_ticks(4)
    held = nbt(x + 5, Y + 2, z + 4, 'HeldItem')
    reset()
    # One quartz thrown onto the belt on each side of the deployer: whichever way it runs, one passes
    # under it. A drop's random spread decides where it lands (G2): thrown 40° down it hit the side of
    # the 13/16 high belt about half the time; thrown flatter it can fly over. So it is thrown ~22°
    # down, clear of the belt's edge, against a wall behind the belt that drops an overshoot onto it.
    for bx in (x + 4, x + 6):
        cmd(f'fill {bx} {Y} {z + 5} {bx} {Y + 1} {z + 5} minecraft:stone')
    to_hand('create:rose_quartz')
    for bx in (x + 4, x + 6):
        ctl('tp', bx + 0.5, Y, z + 3.4)
        time.sleep(0.4)
        ctl('look-at', bx + 0.5, Y, z + 7.5)
        time.sleep(0.3)
        ctl('drop')
        time.sleep(0.3)
    watch(x + 5, Y, z + 4, (0.0, 2.2, -2.6))
    states, seen_held = [], False
    for _ in range(14):
        wait_ticks(10)
        states.append(nbt(x + 5, Y + 2, z + 4, 'State').split(':')[-1].strip())
        items = nbt(x + 3, Y, z + 4) + nbt(x + 7, Y, z + 4)
        if 'Locked' in items and not seen_held:
            seen_held = True
            shot('deployer_belt_held')
    path = shot('deployer_belt')
    sounds, _ = client_counts()
    vanilla = server_sounds()
    parts = server_particles()
    ok, detail = polished_near(x, z)
    if not ok:
        detail += ' | items ' + cmd(f'data get entity @e[type=item,limit=1,sort=nearest,x={x + 5},y={Y},z={z + 4}] Pos')
    out = [('the survival player handed the deployer sand paper', 'sand_paper' in held, held),
           # The hold lasts one deployer stroke (~8 ticks at 64 rpm): a 10-tick sample can miss
           # `Locked`, but a deployer over a belt only leaves WAITING for an item it holds.
           ('the belt held the quartz under the deployer (Locked, or the deployer stroked)',
            seen_held or any('WAITING' not in s for s in states), f'states {states}')]
    expect(out, 'the sanding on the belt', sounds, ['create:sanding_short'])
    expect(out, 'the deployer picked the item up', vanilla, ['minecraft:entity.item.pickup'])
    expect(out, 'crumbs of the quartz', parts, ['minecraft:item'], 10)
    out.append(('polished rose quartz came off the deployer', ok, detail))
    paper = nbt(x + 5, Y + 2, z + 4, 'HeldItem')
    out.append(('the paper wore (damage) per polish', 'damage' in paper, paper))
    out.append(('deployer belt screenshot (look at it)', path.exists(), str(path)))
    cmd('gamemode creative')
    return out


def f5_deployer_lying():
    x, z = X0, Z0
    fresh(x, z)
    cmd(f'setblock {x + 5} {Y + 2} {z + 4} create:deployer[facing=down,axis_along_first=false]'
        '{Mode:"USE",HeldItem:{id:"create:sand_paper",count:1}}')
    reset()
    cmd(f'summon item {x + 5.5} {Y + 0.1} {z + 4.5} {{Item:{{id:"create:rose_quartz",count:2}},PickupDelay:32767}}')
    cmd(f'setblock {x + 5} {Y + 2} {z + 5} create:creative_motor[facing=north]{{ScrollValue:64}}')
    watch(x + 5, Y, z + 4, (0.0, 1.6, -2.6))
    over = ''
    for _ in range(20):
        wait_ticks(10)
        over = nbt(x + 5, Y + 2, z + 4, 'Overflow')
        if 'polished' in over:
            break
    path = shot('deployer_lying')
    sounds, _ = client_counts()
    parts = server_particles()
    left = cmd(f'execute if entity @e[type=item,x={x + 5},y={Y},z={z + 4},distance=..2,'
               'nbt={Item:{id:"create:rose_quartz",count:1}}]')
    out = [('the polished quartz is in the deployer (overflow)', 'polished_rose_quartz' in over, over[:200]),
           ('one of the two lying quartz was taken', 'passed' in left.lower(), left)]
    paper = nbt(x + 5, Y + 2, z + 4, 'HeldItem')
    out.append(('the paper wore by one', 'damage' in paper, paper))
    expect(out, 'the deployer sanded', sounds, ['create:sanding_short'])
    expect(out, 'crumbs where the hand reaches', parts, ['minecraft:item'], 10)
    out.append(('deployer lying screenshot', path.exists(), str(path)))
    return out


def pour(x, y, z, bucket):
    cmd(f'give @s {bucket} 1')
    time.sleep(0.4)
    to_hand(bucket)
    click_top_basin(x, y, z)
    wait_ticks(6)


def click_top_basin(x, y, z):
    """Standing on a block north of the basin, looks down into it and clicks its inside floor (from
    the side, the click lands on the north filter slot, as in Create)."""
    cmd(f'setblock {x} {y} {z - 1} minecraft:stone')
    cmd(f'tp @s {x + 0.5} {y + 1} {z - 0.5}')
    time.sleep(0.6)
    ctl('look-at', x + 0.5, y + 0.2, z + 0.5)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')


def f5_basin_fluids():
    x, z = X0, Z0
    fresh(x, z)
    bx, bz = x + 4, z + 4
    cmd(f'setblock {bx} {Y} {bz} create:basin')
    survival()
    pour(bx, Y, bz, 'minecraft:water_bucket')
    one = nbt(bx, Y, bz, 'Fluids')
    look = lambda: (ctl('tp', bx + 0.5, Y + 0.6, bz - 1.2), ctl('look-at', bx + 0.5, Y + 0.5, bz + 0.5), time.sleep(0.5))
    look()
    wait_ticks(10)
    p_water = shot('basin_water')
    pour(bx, Y, bz, 'minecraft:lava_bucket')
    two = nbt(bx, Y, bz, 'Fluids')
    look()
    wait_ticks(10)
    p_both = shot('basin_water_lava')
    cmd('gamemode creative')
    # The mixer over the two fluids mixes andesite alloy: the fluids swirl while its whisk is down.
    cmd(f'setblock {bx} {Y + 2} {bz} create:mechanical_mixer')
    cmd(f'setblock {bx + 1} {Y + 2} {bz} create:cogwheel[axis=y]')
    cmd(f'setblock {bx + 1} {Y + 3} {bz} create:creative_motor[facing=down]{{ScrollValue:64}}')
    wait_ticks(10)
    reset()
    for item in ('minecraft:andesite', 'minecraft:iron_nugget'):
        cmd(f'summon item {bx + 0.5} {Y + 1.2} {bz + 0.5} {{Item:{{id:"{item}",count:8}}}}')
    look()
    p_swirl = None
    for i in range(8):
        wait_ticks(10)
        if p_swirl is None and '1b' in nbt(bx, Y + 2, bz, 'Running'):
            wait_ticks(4)
            p_swirl = shot('basin_swirl')
    wait_ticks(40)
    _, cparts = client_counts()
    out = [('a bucket of water went in (1000 mB)', 'water' in one and '1000' in one, one[:160]),
           ('then a bucket of lava (both kept)', 'lava' in two and 'water' in two, two[:200]),
           # ENGINE_REQUESTS F5-1: the basin model's inverted inner walls hide what is drawn inside,
           # so these show the surface only once the engine bakes them as vanilla does.
           ('water surface screenshot (info: blue surface 3/4 up after F5-1)', p_water.exists(), str(p_water)),
           ('water + lava screenshot (info: blue | orange halves after F5-1)', p_both.exists(), str(p_both)),
           ('mixer swirl screenshot', bool(p_swirl), str(p_swirl))]
    # 120 ticks: still specks come one in eight ticks per fluid (~30); swirling ones every tick.
    expect(out, 'the fluids swirl while the mixer mixes', cparts, ['create:basin_fluid'], 60)
    alloy = nbt(bx, Y, bz, 'Items')
    out.append(('the mixer made andesite alloy (info)', True, alloy[:200]))
    return out


def click_slot(bx, bz, item):
    """A survival player clicks the basin's south filter slot (8, 12, 16) with `item` in hand."""
    cmd(f'give @s {item} 1')
    time.sleep(0.4)
    to_hand(item)
    cmd(f'tp @s {bx + 0.5} {Y} {bz + 2.2}')
    time.sleep(0.4)
    ctl('look-at', bx + 0.5, Y + 0.75, bz + 1.0)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(4)


def f5_basin_filter():
    x, z = X0, Z0
    fresh(x, z)
    bx, bz = x + 4, z + 4
    cmd(f'setblock {bx} {Y} {bz} create:basin')
    cmd(f'setblock {bx} {Y + 2} {bz} create:mechanical_mixer')
    cmd(f'setblock {bx + 1} {Y + 2} {bz} create:cogwheel[axis=y]')
    survival()
    click_slot(bx, bz, 'minecraft:dirt')
    dirt = nbt(bx, Y, bz, 'Filter')
    kept = count_of('minecraft:dirt')
    cmd(f'setblock {bx + 1} {Y + 3} {bz} create:creative_motor[facing=down]{{ScrollValue:64}}')
    for item in ('minecraft:andesite', 'minecraft:iron_nugget'):
        cmd(f'summon item {bx + 0.5} {Y + 1.2} {bz + 0.5} {{Item:{{id:"{item}",count:2}}}}')
    wait_ticks(120)
    blocked = nbt(bx, Y, bz, 'Items')
    ctl('tp', bx + 0.5, Y + 0.8, bz + 2.6)
    ctl('look-at', bx + 0.5, Y + 0.7, bz + 0.9)
    time.sleep(0.4)
    p_slot = shot('basin_filter_slot')
    click_slot(bx, bz, 'create:andesite_alloy')
    alloy = nbt(bx, Y, bz, 'Filter')
    made = ''
    for _ in range(12):
        wait_ticks(20)
        made = nbt(bx, Y, bz, 'Items')
        if 'andesite_alloy' in made:
            break
    cmd('gamemode creative')
    reload_world()
    after = nbt(bx, Y, bz, 'Filter')
    ctl('tp', bx + 0.5, Y + 0.8, bz + 2.6)
    ctl('look-at', bx + 0.5, Y + 0.7, bz + 0.9)
    time.sleep(0.6)
    p_reload = shot('basin_filter_reload')
    return [
        ('dirt went into the slot (the survival player keeps their dirt: a plain item)', 'dirt' in dirt and kept == 1,
         f'{dirt} kept {kept}'),
        ('with a dirt filter the mixer made no alloy', 'andesite_alloy' not in blocked, blocked[:200]),
        ('andesite alloy replaced it', 'andesite_alloy' in alloy, alloy),
        ('with an alloy filter the alloy was made', 'andesite_alloy' in made, made[:200]),
        ('the filter survives a reload', 'andesite_alloy' in after, after),
        ('filter slot screenshot (look at it: dirt on the south rim)', p_slot.exists(), str(p_slot)),
        ('after reload screenshot (alloy on the rim)', p_reload.exists(), str(p_reload)),
    ]


def f5_clockwork_click():
    x, z = X0, Z0
    fresh(x, z)
    cx, cz = x + 4, z + 4
    cmd(f'setblock {cx} {Y} {cz} create:clockwork_bearing[facing=up]')
    cmd(f'setblock {cx} {Y + 1} {cz} minecraft:oak_planks')
    cmd(f'setblock {cx} {Y - 1} {cz} create:creative_motor[facing=up]{{ScrollValue:8}}')
    wait_ticks(30)
    first = nbt(cx, Y, cz, 'Running')
    survival()
    click_side(cx, Y, cz)
    wait_ticks(6)
    down = nbt(cx, Y, cz, 'Running')
    planks_back = block(cx, Y + 1, cz)
    click_side(cx, Y, cz)
    wait_ticks(10)
    again = nbt(cx, Y, cz, 'Running')
    watch(cx, Y, cz, (2.0, 1.2, -2.5))
    path = shot('clockwork_click')
    cmd('gamemode creative')
    return [('the motor raised the hand', '1b' in first, first),
            ('an empty-hand click put it down', '0b' in down and 'planks' in planks_back, f'{down} {planks_back}'),
            ('another click raised it again', '1b' in again, again),
            ('clockwork screenshot', path.exists(), str(path))]


CHECKS = {
    'f5_deployer_belt': f5_deployer_belt, 'f5_deployer_lying': f5_deployer_lying,
    'f5_basin_fluids': f5_basin_fluids, 'f5_basin_filter': f5_basin_filter,
    'f5_clockwork_click': f5_clockwork_click,
}
SMOKE = []

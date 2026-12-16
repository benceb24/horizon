"""In-game checks of package X1: potato cannon, extendo grip, backtank (see ingame.py; helpers in
ingame_lib.py).

- `cannon`: a survival player fires the cannon at a pig, a zombie and an armour stand. Potatoes
  take 5 health, carrots 4, the reload stops a second shot, the ammo and the cannon's durability
  go down, the armour stand ignores the hit (Create's damage type doesn't break stands), a potato
  dropped on the floor doesn't plant (Create 6.0.10 on NeoForge: vanilla crops aren't
  `SpecialPlantable`), a melon places a melon block. Screenshots of a potato in flight.
- `backtank`: a backtank placed by the player under a turning shaft fills (5 air a tick at 256 rpm),
  keeps its air over a reload, is put on by an empty-handed click, and worn with a diving helmet
  keeps the player breathing under water while its air goes down once a second; the HUD shows the
  air left. Worn, it pays for a cannon shot (4 air) instead of the cannon's durability.
- `extendo`: the grip in the off hand adds 3 to the block reach, both hands 5, and the entity reach
  becomes Create's (7 and 9 in survival, 8 and 10 in creative); the player
  places and breaks blocks 7 blocks away, which the grip pays for (durability or backtank air).

Screenshots go to .local/create-95/shots/x1 (CREATE_SHOTS overrides).
"""
import json
import os
import re
import time
from pathlib import Path

from ingame_lib import *  # noqa: F401,F403

SHOTS = Path(os.environ.get('CREATE_SHOTS', '/home/benceb/workspaces/horizon/.local/create-95/shots/x1'))


def clear_chat():
    """F3+D: vanilla clears the chat, so a HUD screenshot shows the world."""
    ctl('key', 'f3', 'down')
    ctl('key', 'd', 'tap')
    ctl('key', 'f3', 'up')
    time.sleep(0.2)


def shot(name, hud=False):
    SHOTS.mkdir(parents=True, exist_ok=True)
    path = SHOTS / f'{name}.png'
    if hud:
        clear_chat()
        ctl('screenshot', str(path))
    else:
        clean_shot(path)
    return str(path)


def num(text, default=None):
    m = re.search(r'(-?\d+(?:\.\d+)?)[fdbsL]?\s*$', text.strip())
    return float(m.group(1)) if m else default


def health(selector):
    return num(cmd(f'data get entity {selector} Health'))


def held_damage(slot='SelectedItem'):
    out = cmd(f'data get entity @s {slot}')
    m = re.search(r'"minecraft:damage":\s*(\d+)', out)
    return int(m.group(1)) if m else 0


def worn_air():
    out = cmd('data get entity @s equipment.chest')
    m = re.search(r'"create:backtank_air":\s*(\d+)', out)
    return int(m.group(1)) if m else None


def server_look_reached(target, timeout=3.0):
    """Waits until the server has the player's new look at `target` (the client sends it with its
    next movement packet; under load a click right after `look-at` could fire along the old one)."""
    import math
    end = time.time() + timeout
    while time.time() < end:
        pos = re.findall(r'(-?\d+(?:\.\d+)?)d', cmd('data get entity @s Pos'))
        rot = re.findall(r'(-?\d+(?:\.\d+)?)f', cmd('data get entity @s Rotation'))
        if len(pos) == 3 and len(rot) == 2:
            dx, dy, dz = target[0] - float(pos[0]), target[1] - (float(pos[1]) + 1.62), target[2] - float(pos[2])
            yaw = math.degrees(math.atan2(-dx, dz))
            pitch = math.degrees(-math.atan2(dy, math.hypot(dx, dz)))
            dyaw = (float(rot[0]) - yaw + 180) % 360 - 180
            if abs(dyaw) < 2 and abs(float(rot[1]) - pitch) < 2:
                return True
        time.sleep(0.1)
    return False


def fire_at(target, wait=1.5, settle=True):
    ctl('look-at', *target)
    time.sleep(0.4)
    if settle and not server_look_reached(target):
        # The look never reached the server (dropped while a teleport was unconfirmed): turn the
        # player there server-side, then aim the client again.
        cmd(f'tp @s ~ ~ ~ facing {target[0]} {target[1]} {target[2]}')
        time.sleep(0.4)
        ctl('look-at', *target)
        time.sleep(0.4)
        server_look_reached(target)
    ctl('mouse', 'right', 'click')
    time.sleep(wait)


def check_cannon():
    x, z = 400, 0
    arena(x, z)
    out = []
    cmd('kill @e[type=!player,distance=..40]')
    # The nearest one: a pig of an earlier check (or a natural one) far away isn't the target.
    cmd('gamemode survival')
    cmd('clear @s')
    cmd(f'summon minecraft:pig {x + 8.5} {Y} {z + 8.5} {{NoAI:1b,PersistenceRequired:1b}}')
    cmd('item replace entity @s hotbar.0 with create:potato_cannon')
    cmd('item replace entity @s hotbar.1 with minecraft:potato 16')
    ctl('select', 1)
    time.sleep(0.5)
    cmd(f'tp @s {x + 0.5} {Y} {z + 0.5}')
    time.sleep(0.5)
    before = health('@e[type=pig,limit=1,sort=nearest]')
    fire_at((x + 8.5, Y + 0.5, z + 8.5), wait=0.15)
    fire_at((x + 8.5, Y + 0.5, z + 8.5), wait=1.5, settle=False)  # inside the 15-tick reload: no shot
    after = health('@e[type=pig,limit=1,sort=nearest]')
    out.append(('a potato takes 5 health from a pig; a second click inside the reload fires nothing',
                before == 10 and after == 5 and count_of('minecraft:potato') == 15,
                f'{before} -> {after}, potatoes {count_of("minecraft:potato")}'))
    out.append(('the cannon wore by 1 (no backtank)', held_damage() == 1, cmd('data get entity @s SelectedItem')))
    # Carrots: 4 damage.
    cmd('kill @e[type=pig]')
    cmd(f'summon minecraft:pig {x + 4.5} {Y} {z + 10.5} {{NoAI:1b,PersistenceRequired:1b}}')
    cmd('item replace entity @s hotbar.1 with minecraft:carrot 4')
    time.sleep(1.0)
    fire_at((x + 4.5, Y + 0.5, z + 10.5))
    out.append(('a carrot takes 4', health('@e[type=pig,limit=1,sort=nearest]') == 6, str(health('@e[type=pig,limit=1,sort=nearest]'))))
    # A zombie (2 armour): 5 * (1 - 0.4 / 25) = 4.92 in the shade.
    cmd('kill @e[type=pig]')
    cmd(f'fill {x + 6} {Y + 3} {z + 6} {x + 10} {Y + 3} {z + 10} minecraft:stone')
    # Not peaceful: a zombie summoned there is gone on its first tick (the burner and survival
    # checks leave the world on peaceful).
    was = re.search(r'difficulty is (\w+)', cmd('difficulty'), re.I)
    cmd('difficulty easy')
    cmd(f'summon minecraft:zombie {x + 8.5} {Y} {z + 8.5} {{NoAI:1b,PersistenceRequired:1b}}')
    cmd('item replace entity @s hotbar.1 with minecraft:potato 16')
    time.sleep(1.0)
    fire_at((x + 8.5, Y + 1.0, z + 8.5))
    hz = health('@e[type=zombie,limit=1,sort=nearest]')
    out.append(('a potato on a zombie: 4.92 after its armour', hz is not None and abs(hz - 15.08) < 0.05, str(hz)))
    cmd('kill @e[type=zombie]')
    if was:
        cmd(f'difficulty {was.group(1).lower()}')
    # An armour stand ignores it (not direct, not `always_kills_armor_stands`), and the potato is gone.
    cmd(f'summon minecraft:armor_stand {x + 8.5} {Y} {z + 8.5}')
    time.sleep(1.0)
    fire_at((x + 8.5, Y + 1.0, z + 8.5))
    stands = cmd('execute if entity @e[type=armor_stand]')
    left = cmd('execute if entity @e[type=item_display]')
    out.append(('an armour stand takes the hit and stays; no projectile is left',
                'passed' in stands.lower() and 'passed' not in left.lower(), f'{stands} | {left}'))
    cmd('kill @e[type=armor_stand]')
    # A potato into the floor: Create's `plant_crop` needs a SpecialPlantable, which potatoes aren't.
    cmd(f'fill {x + 2} {Y - 1} {z + 6} {x + 4} {Y - 1} {z + 8} minecraft:farmland')
    time.sleep(1.0)
    fire_at((x + 3.5, Y - 0.1, z + 7.5))
    planted = block(x + 3, Y, z + 7)
    out.append(('a potato into farmland plants nothing (as Create 6.0.10)', 'potatoes' not in planted, planted))
    # A melon lands as a block.
    cmd('item replace entity @s hotbar.1 with minecraft:melon 2')
    time.sleep(1.0)
    fire_at((x + 8.5, Y - 0.1, z + 3.5))
    found = any('melon' in block(x + dx, Y, z + dz) for dx in range(6, 11) for dz in range(1, 6))
    out.append(('a melon fired into the floor places a melon block', found, ''))
    # In flight.
    cmd('item replace entity @s hotbar.1 with minecraft:potato 16')
    cmd(f'tp @s {x + 0.5} {Y} {z + 0.5}')
    time.sleep(1.0)
    ctl('look-at', x + 8.5, Y + 3, z + 40)
    time.sleep(0.4)
    ctl('mouse', 'right', 'click')
    time.sleep(0.12)
    out.append(('screenshot: a potato in flight (look at it)', True, shot('potato_flight')))
    cmd('gamemode creative')
    return out


def check_backtank():
    x, z = 440, 0
    arena(x, z)
    out = []
    cmd('kill @e[type=!player,distance=..40]')
    cmd('clear @s')
    cmd('gamemode creative')
    # Placed by the player, facing them.
    hold('create:copper_backtank', 1)
    cmd(f'tp @s {x + 4.5} {Y} {z + 1.5}')
    time.sleep(0.4)
    ctl('look-at', x + 4.5, Y - 0.5, z + 4.5)
    time.sleep(0.3)
    ctl('interact', x + 4, Y - 1, z + 4, 'up')
    wait_ticks(5)
    placed = block(x + 4, Y, z + 4)
    out.append(('the backtank item places the block', 'copper_backtank' in placed, placed))
    cmd(f'setblock {x + 4} {Y + 1} {z + 4} create:shaft[axis=y]')
    cmd(f'setblock {x + 4} {Y + 2} {z + 4} create:creative_motor[facing=down]{{ScrollValue:256}}')
    wait_ticks(40)
    a1 = num(nbt(x + 4, Y, z + 4, 'Air'), 0)
    wait_ticks(20)
    a2 = num(nbt(x + 4, Y, z + 4, 'Air'), 0)
    out.append(('on a 256 rpm shaft it fills 5 air a tick', a1 > 0 and 90 <= a2 - a1 <= 110, f'{a1} -> {a2}'))
    cmd(f'tp @s {x + 6.5} {Y + 1} {z + 2.5}')
    time.sleep(0.4)
    ctl('look-at', x + 4.5, Y + 0.5, z + 4.5)
    time.sleep(1.0)
    out.append(('screenshot: the backtank turning under the shaft (look at it)', True, shot('backtank_filling')))
    # A reload in the middle of filling keeps the air.
    reload_world()
    a3 = num(nbt(x + 4, Y, z + 4, 'Air'), 0)
    out.append(('a reload keeps its air', a3 >= a2, f'{a2} -> {a3}'))
    wait_ticks(200)
    full = num(nbt(x + 4, Y, z + 4, 'Air'), 0)
    out.append(('it stops at 900', full == 900, str(full)))
    # Put on with an empty hand.
    cmd('setblock {} {} {} minecraft:air'.format(x + 4, Y + 2, z + 4))
    cmd('setblock {} {} {} minecraft:air'.format(x + 4, Y + 1, z + 4))
    cmd('gamemode survival')
    to_hand_empty()
    cmd(f'tp @s {x + 4.5} {Y} {z + 2.5}')
    time.sleep(0.4)
    ctl('look-at', x + 4.5, Y + 0.4, z + 4.2)
    time.sleep(0.3)
    ctl('mouse', 'right', 'click')
    wait_ticks(5)
    air = worn_air()
    out.append(('an empty-handed click puts it on, with its air', 'air' in block(x + 4, Y, z + 4) and air == 900,
                f'{block(x + 4, Y, z + 4)} {cmd("data get entity @s equipment.chest")}'))
    # Under water with a diving helmet.
    cmd('item replace entity @s armor.head with create:copper_diving_helmet')
    cmd(f'fill {x + 8} {Y} {z + 8} {x + 12} {Y + 4} {z + 12} minecraft:water')
    cmd(f'tp @s {x + 10.5} {Y} {z + 10.5}')
    wait_ticks(10)
    before = worn_air()
    wait_ticks(100)
    supply = num(cmd('data get entity @s Air'))
    after = worn_air()
    out.append(('under water the helmet keeps the breath full while the backtank spends 1 air a second',
                supply == 300 and before is not None and after is not None and 4 <= before - after <= 6,
                f'Air {supply}, backtank {before} -> {after}'))
    out.append(('screenshot: the air left beside the hotbar, under water (look at it)', True,
                shot('air_hud', hud=True)))
    cmd(f'fill {x + 8} {Y} {z + 8} {x + 12} {Y + 4} {z + 12} minecraft:air')
    # Worn, it pays for a cannon shot.
    cmd(f'tp @s {x + 0.5} {Y} {z + 0.5}')
    cmd('item replace entity @s hotbar.0 with create:potato_cannon')
    cmd('item replace entity @s hotbar.1 with minecraft:potato 4')
    ctl('select', 1)
    time.sleep(0.8)
    before = worn_air()
    fire_at((x + 8.5, Y + 1, z + 12.5))
    after = worn_air()
    out.append(('a cannon shot costs the backtank 4 air (900 / 200) and the cannon no durability',
                before is not None and after == before - 4 and held_damage() == 0, f'{before} -> {after}, damage {held_damage()}'))
    out.append(('the cannon shows the backtank\'s bar (look at it)', True, shot('cannon_bar', hud=True)))
    # `BacktankUtil.sendWarning`: passing a tenth of the max (90) shows "low" as a subtitle, passing
    # 1 shows "depleted" (Create sends title times 10/40/10, the subtitle, then an empty title).
    for air, name, word in ((92, 'low', 'low'), (4, 'depleted', 'depleted')):
        cmd(f'item replace entity @s armor.chest with create:copper_backtank[create:backtank_air={air}]')
        time.sleep(1.0)  # past the reload
        fire_at((x + 8.5, Y + 1, z + 12.5), wait=0.4)
        msgs = ctl('messages', 1)
        titles = json.dumps({k: v for k, v in msgs.items() if 'title' in k.lower()})
        bar = json.dumps(msgs.get('actionbar'))
        out.append((f'passing the {name} threshold shows Create\'s warning as a subtitle, not on the action bar',
                    word in titles.lower() and word not in bar.lower(), f'air {air} -> {worn_air()}: {titles[:200]} | bar {bar[:80]}'))
        out.append((f'screenshot: the {name} air subtitle (look at it)', True, shot(f'backtank_{name}', hud=True)))
        time.sleep(3.5)  # the title fades (10 + 40 + 10 ticks)
    cmd('item replace entity @s armor.head with minecraft:air')
    cmd('item replace entity @s armor.chest with minecraft:air')
    cmd('gamemode creative')
    return out


def reach():
    return num(cmd('attribute @s minecraft:block_interaction_range get'))


def entity_reach():
    return num(cmd('attribute @s minecraft:entity_interaction_range get'))


def check_extendo():
    x, z = 480, 0
    arena(x, z)
    out = []
    cmd('clear @s')
    cmd('gamemode survival')
    base = reach()
    cmd('item replace entity @s weapon.offhand with create:extendo_grip')
    wait_ticks(5)
    single = reach()
    # Create picks entities out to the block reach (less 0.5 in survival): 4.5 + 3 - 0.5 = 7, so
    # the entity range (3 in survival) gets +4 for one grip and +6 for two (9).
    out.append(('the grip in the off hand: block reach +3, entity reach 7 (Create picks entities at block reach)',
                single is not None and base is not None and abs(single - base - 3) < 1e-6 and abs(entity_reach() - 7) < 1e-6,
                f'{base} -> {single}, entity {entity_reach()}'))
    cmd('item replace entity @s weapon.mainhand with create:extendo_grip')
    wait_ticks(5)
    dual = reach()
    out.append(('a grip in each hand: block +5, entity reach 9', dual is not None and abs(dual - base - 5) < 1e-6
                and abs(entity_reach() - 9) < 1e-6, f'{dual}, entity {entity_reach()}'))
    cmd('gamemode creative')
    wait_ticks(5)
    out.append(('in creative two grips give entity reach 10 (5 + 5)', abs(entity_reach() - 10) < 1e-6, str(entity_reach())))
    cmd('gamemode survival')
    cmd('item replace entity @s weapon.mainhand with minecraft:dirt 16')
    wait_ticks(5)
    # Place on a block 7 blocks from the eye (beyond 4.5, within 7.5).
    cmd(f'setblock {x + 4} {Y} {z + 8} minecraft:stone')
    cmd(f'tp @s {x + 4.5} {Y} {z + 1.5} 0 0')
    time.sleep(0.5)
    ctl('look-at', x + 4.5, Y + 1.0, z + 8.5)
    time.sleep(0.4)
    ctl('mouse', 'right', 'click')
    wait_ticks(5)
    placed = block(x + 4, Y + 1, z + 8)
    out.append(('a block placed 7 blocks away', 'dirt' in placed, placed))
    out.append(('placing wore the grip by 1', held_damage('equipment.offhand') == 1,
                cmd('data get entity @s equipment.offhand')))
    if 'dirt' not in placed:
        cmd(f'setblock {x + 4} {Y + 1} {z + 8} minecraft:dirt')
    # Break it from there (survival: hold attack until it goes). Dirt: the wear is seen through the
    # block's drops, which a block broken without its tool (stone by hand) doesn't make.
    ctl('look-at', x + 4.5, Y + 1.5, z + 8.5)
    time.sleep(0.3)
    ctl('mouse', 'left', 'down')
    end = time.time() + 12
    while time.time() < end and 'air' not in block(x + 4, Y + 1, z + 8):
        time.sleep(0.1)
    ctl('mouse', 'left', 'up')
    wait_ticks(3)  # the wear lands on the level tick after the break
    gone = block(x + 4, Y + 1, z + 8)
    out.append(('the block broken from 7 blocks away', 'air' in gone, gone))
    out.append(('breaking wore the grip again', held_damage('equipment.offhand') == 2,
                cmd('data get entity @s equipment.offhand')))
    # `consumeDurabilityOnBlockBreak` wears on every break, also one without drops (stone by hand).
    cmd(f'setblock {x + 4} {Y + 1} {z + 8} minecraft:stone')
    to_hand_empty()
    ctl('look-at', x + 4.5, Y + 1.5, z + 8.5)
    time.sleep(0.3)
    ctl('mouse', 'left', 'down')
    end = time.time() + 15
    while time.time() < end and 'air' not in block(x + 4, Y + 1, z + 8):
        time.sleep(0.1)
    ctl('mouse', 'left', 'up')
    wait_ticks(2)
    out.append(('breaking stone by hand (no drops) wears the grip too', 'air' in block(x + 4, Y + 1, z + 8)
                and held_damage('equipment.offhand') == 3, cmd('data get entity @s equipment.offhand')))
    # Hits: `attacksByExtendoGripHaveMoreKnockback` (+2 strength) and `bufferLivingAttackEvent`
    # (the grip wears for a hit the player causes, held in either hand).
    out += hit_knockback(x, z)
    # Without the grip, back to the vanilla reach.
    cmd('item replace entity @s weapon.offhand with minecraft:air')
    wait_ticks(5)
    out.append(('the grip put away: the reach is vanilla again', reach() == base, str(reach())))
    cmd('gamemode creative')
    return out


def push(x, z, grip):
    """How far a punch (empty main hand, grip in the off hand or not) moves a pig in 5 ticks."""
    cmd('kill @e[type=pig]')
    cmd(f'item replace entity @s weapon.offhand with {"create:extendo_grip" if grip else "minecraft:air"}')
    # NoAI mobs don't move at all; a slowed pig only moves by the push.
    cmd(f'summon minecraft:pig {x + 4.5} {Y} {z + 12.5} {{PersistenceRequired:1b,Tags:["kb"]}}')
    cmd('effect give @e[tag=kb] minecraft:slowness 60 255 true')
    cmd(f'tp @s {x + 4.5} {Y} {z + 10.5} 0 0')
    to_hand_empty()
    time.sleep(1.2)  # a full attack cooldown, and the pig on the client
    ctl('look-at', x + 4.5, Y + 0.5, z + 12.5)
    time.sleep(0.3)
    before = cmd('data get entity @e[tag=kb,limit=1] Pos')
    ctl('mouse', 'left', 'click')
    wait_ticks(5)
    after = cmd('data get entity @e[tag=kb,limit=1] Pos')
    p0 = [float(v) for v in re.findall(r'(-?\d+(?:\.\d+)?)d', before)]
    p1 = [float(v) for v in re.findall(r'(-?\d+(?:\.\d+)?)d', after)]
    if len(p0) != 3 or len(p1) != 3:
        return None, f'{before} | {after}'
    moved = ((p1[0] - p0[0]) ** 2 + (p1[2] - p0[2]) ** 2) ** 0.5
    return moved, f'{p0} -> {p1}'


def hit_knockback(x, z):
    out = []
    plain, d0 = push(x, z, grip=False)
    gripped, d1 = push(x, z, grip=True)
    worn = held_damage('equipment.offhand')
    out.append(('a punch with the grip held knocks a pig back much further (+2 strength)',
                plain is not None and gripped is not None and gripped > plain + 1.0,
                f'without {plain} ({d0}), with {gripped} ({d1})'))
    out.append(('a hit the player makes wears the off-hand grip', worn == 1, cmd('data get entity @s equipment.offhand')))
    cmd('kill @e[type=pig]')
    return out


CHECKS = {'x1_cannon': check_cannon, 'x1_backtank': check_backtank, 'x1_extendo': check_extendo}
SMOKE = []

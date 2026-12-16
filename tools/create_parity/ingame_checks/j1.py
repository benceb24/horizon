"""In-game checks of package J1 (see ingame.py; helpers in ingame_lib.py). Area: x 0-100, z 28000.

- `j1_deployer_default`: a deployer put down with no data (as `/setblock` or a schematicannon's
  print does) uses, as a fresh one does in Create: turned by a motor with an empty hand, it flips
  the lever under it. A deployer whose data says `PUNCH` beside it leaves its lever alone.
"""
from ingame_lib import *  # noqa: F401,F403

Z = 28000


def check_deployer_default():
    x, z = 0, Z
    arena(x, z)
    out = []
    for dx, data in ((4, ''), (8, '{Mode:"PUNCH"}')):
        # The lever on the floor two below the deployer, where its hand reaches (`check_deployer_down`).
        cmd(f'setblock {x + dx} {Y} {z + 4} minecraft:lever[face=floor,facing=north,powered=false]')
        cmd(f'setblock {x + dx} {Y + 2} {z + 4} create:deployer[facing=down,axis_along_first=false]{data}')
        cmd(f'setblock {x + dx} {Y + 2} {z + 5} create:creative_motor[facing=north]{{ScrollValue:64}}')
    ctl('tp', x + 6.5, Y, z + 1.5)
    # Each use flips the lever: sample it, a deployer keeps going.
    seen = {4: set(), 8: set()}
    for _ in range(40):
        wait_ticks(4)
        for dx in seen:
            seen[dx].add('powered=true' in block(x + dx, Y, z + 4))
    mode = nbt(x + 4, Y + 2, z + 4, 'Mode')
    out.append(('a deployer with no mode in its data uses: it flips the lever under it',
                True in seen[4], f'lever powered seen {sorted(seen[4])}; Mode {mode}'))
    out.append(('a deployer set to punch leaves its lever alone', seen[8] == {False}, f'lever powered seen {sorted(seen[8])}'))
    return out


CHECKS = {'j1_deployer_default': check_deployer_default}
SMOKE = []

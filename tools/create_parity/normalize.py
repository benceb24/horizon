"""Turns each server's command output into one comparable shape.

Field mapping (Create 6.0.10 on NeoForge -> the Horizon port), see README.md:

| meaning | Create (Java) block entity NBT | Horizon port block entity NBT |
|---|---|---|
| speed a block turns at (rpm, 0 when overstressed) | `Speed`, 0 when `Network.Stress > Network.Capacity` | `Speed` |
| speed before overstress | `Speed` | `Theoretical` |
| overstressed | `Network.Stress > Network.Capacity` (Create derives it) | `Overstressed` |
| network stress / capacity (su) | `Network.Stress` / `Network.Capacity` | `Stress` / `Capacity` |
| items held | every item stack in the NBT (`HeldItem.Item`, `OutputBuffer.Items`, `InputItems`, `OutputItems`, `InputInventory`, `OutputInventory`...) | every item stack in the NBT except `Display` (the client copy) |
| items on a belt | the controller's `Inventory.Items[].Pos` (blocks from the start) | item entities above the belt, measured from the start block's edge |
"""

from collections import Counter

ROUND = 3


def r(v):
    return round(float(v), ROUND)


def kinetic(side, nbt):
    if nbt is None:
        return {'block_entity': False}
    if side == 'oracle':
        net = nbt.get('Network') or {}
        stress, capacity = float(net.get('Stress', 0)), float(net.get('Capacity', 0))
        raw = float(nbt.get('Speed', 0))
        over = bool(net) and capacity < stress
        return {'speed': r(0 if over else raw), 'theoretical': r(raw), 'overstressed': over,
                'stress': r(stress), 'capacity': r(capacity)}
    return {'speed': r(nbt.get('Speed', 0)), 'theoretical': r(nbt.get('Theoretical', nbt.get('Speed', 0))),
            'overstressed': bool(nbt.get('Overstressed', 0)), 'stress': r(nbt.get('Stress', 0)),
            'capacity': r(nbt.get('Capacity', 0))}


SKIP_KEYS = {'Display'}


def stacks(nbt, top=True):
    """Every item stack inside a block entity's NBT, as a Counter of id -> count."""
    out = Counter()
    if isinstance(nbt, dict):
        if not top and isinstance(nbt.get('id'), str) and 'amount' not in nbt and ':' in nbt['id'] \
                and ('count' in nbt or 'Count' in nbt or set(nbt) <= {'id', 'components', 'Slot'}):
            out[nbt['id']] += int(nbt.get('count', nbt.get('Count', 1)))
            return out
        for k, v in nbt.items():
            if k in SKIP_KEYS:
                continue
            out += stacks(v, False)
    elif isinstance(nbt, list):
        for v in nbt:
            out += stacks(v, False)
    return out


def contents(nbt):
    if nbt is None:
        return {'block_entity': False}
    return dict(sorted(stacks(nbt).items()))


def fluid_stacks(nbt, out=None):
    """Every fluid stack in a block entity's data, summed by fluid: Create's `FluidStack.save`
    (`{id, amount}`, in `TankContent`, `Tanks`, `InputTanks`...) and the port's `Fluids` list
    alike. Item stacks carry `count`, never `amount`, so they aren't counted. A pipe's flows
    (`Flow.Fluid`) are skipped: they are not held fluid."""
    if out is None:
        out = Counter()
    if isinstance(nbt, dict):
        if isinstance(nbt.get('id'), str) and isinstance(nbt.get('amount'), (int, float)) and 'count' not in nbt:
            if nbt['amount'] > 0:
                out[nbt['id']] += int(nbt['amount'])
            return out
        for k, v in nbt.items():
            if k in ('Flow', 'Display'):
                continue
            fluid_stacks(v, out)
    elif isinstance(nbt, list):
        for v in nbt:
            fluid_stacks(v, out)
    return out


def fluids(nbt):
    if nbt is None:
        return {'block_entity': False}
    return dict(sorted(fluid_stacks(nbt).items()))


def entity_items(entities):
    """Item entities' stacks as a Counter dict."""
    out = Counter()
    for e in entities:
        item = e.get('Item') or {}
        if 'id' in item:
            out[item['id']] += int(item.get('count', item.get('Count', 1)))
    return dict(sorted(out.items()))


def compare(a, b, tol):
    """Whether two normalized values agree; numbers within `tol` (absolute) or 1 %."""
    if isinstance(a, dict) and isinstance(b, dict):
        return set(a) == set(b) and all(compare(a[k], b[k], tol) for k in a)
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(compare(x, y, tol) for x, y in zip(a, b))
    if isinstance(a, bool) or isinstance(b, bool):
        return a == b
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(a - b) <= max(tol, 0.01 * max(abs(a), abs(b)))
    return a == b

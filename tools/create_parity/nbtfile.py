"""Minimal typed NBT read/write (gzip `.dat` files), enough to edit a level.dat in place: each tag is kept as
(type id, value), so writing it back keeps every type."""
import gzip
import struct

_FMT = {1: '>b', 2: '>h', 3: '>i', 4: '>q', 5: '>f', 6: '>d'}


def _read(buf, i, t):
    if t in _FMT:
        size = struct.calcsize(_FMT[t])
        return struct.unpack_from(_FMT[t], buf, i)[0], i + size
    if t in (7, 11, 12):
        n = struct.unpack_from('>i', buf, i)[0]
        i += 4
        fmt, size = {7: ('>b', 1), 11: ('>i', 4), 12: ('>q', 8)}[t]
        return [struct.unpack_from(fmt, buf, i + k * size)[0] for k in range(n)], i + n * size
    if t == 8:
        n = struct.unpack_from('>H', buf, i)[0]
        return buf[i + 2:i + 2 + n].decode('utf-8', 'surrogatepass'), i + 2 + n
    if t == 9:
        et, n = buf[i], struct.unpack_from('>i', buf, i + 1)[0]
        i += 5
        out = []
        for _ in range(n):
            v, i = _read(buf, i, et)
            out.append(v)
        return (et, out), i
    if t == 10:
        out = {}
        while True:
            ct = buf[i]
            i += 1
            if ct == 0:
                return out, i
            name, i = _read(buf, i, 8)
            v, i = _read(buf, i, ct)
            out[name] = (ct, v)
    raise ValueError(f'bad tag {t}')


def _write(t, v):
    if t in _FMT:
        return struct.pack(_FMT[t], v)
    if t in (7, 11, 12):
        fmt = {7: 'b', 11: 'i', 12: 'q'}[t]
        return struct.pack(f'>i{len(v)}{fmt}', len(v), *v)
    if t == 8:
        b = v.encode('utf-8', 'surrogatepass')
        return struct.pack('>H', len(b)) + b
    if t == 9:
        et, items = v
        return bytes([et]) + struct.pack('>i', len(items)) + b''.join(_write(et, x) for x in items)
    if t == 10:
        return b''.join(bytes([ct]) + _write(8, k) + _write(ct, cv) for k, (ct, cv) in v.items()) + b'\x00'
    raise ValueError(f'bad tag {t}')


def read(path):
    buf = gzip.decompress(open(path, 'rb').read())
    name, i = _read(buf, 1, 8)
    value, _ = _read(buf, i, 10)
    return name, value


def write(path, name, value):
    open(path, 'wb').write(gzip.compress(b'\x0a' + _write(8, name) + _write(10, value)))

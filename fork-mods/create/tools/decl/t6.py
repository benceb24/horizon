"""Block and item declarations of package T6 (see prepare.py, "Feature packages' declarations")."""

# `SignalBlock`'s default state: an entry signal, unpowered (Create's blockstate file lists
# `cross_signal` first, which would make it the default).
DEFAULTS = {"track_signal": {"type": "entry_signal", "powered": "false"}}

# `SignalBlockEntity` and `TrackObserverBlockEntity` (`trains::signal`), replacing T2's plain
# targeting block entity for these two blocks. A set: merges with T2's.
BLOCK_ENTITIES = {"track_signal", "track_observer"}

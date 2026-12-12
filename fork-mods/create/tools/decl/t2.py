"""Block and item declarations of package T2 (see prepare.py, "Feature packages' declarations")."""

# The track targets get a plain targeting block entity (`trains::graph::targeting`) until T3
# (stations) and T6 (signals, observers) give them their own. A set: theirs merges with it.
BLOCK_ENTITIES = {"track_station", "track_signal", "track_observer"}

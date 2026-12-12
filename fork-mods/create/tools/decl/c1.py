"""Block and item declarations of package C1 (see prepare.py, "Feature packages' declarations").

Contraption controls, the elevator pulley and the elevator contact get the block entities C1's code
gives them (`ContraptionControlsBlockEntity`, `ElevatorPulleyBlockEntity`, `ElevatorContactBlockEntity`).
Seats keep their prepared declarations (their entity is a vanilla interaction).
"""

BLOCK_ENTITIES = {"contraption_controls", "elevator_pulley", "elevator_contact"}

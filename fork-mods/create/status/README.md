# Package status

One file per Create-95 package: `status/<id>.md` (`t1.md`, `k2.md`, ...). The package writes its own
file; nobody else edits it, and `STATUS.md` is not edited by packages. Keep it short and plain.

```markdown
# <ID> — <goal in a few words>

Branch `<branch>` at `<commit>`, game build `<g0|g1|g2>`.

## Works
- What a player can do now, one line each, with the Create class it follows.

## Checked in game
- `ingame.py <check>`: what the scripted player did and saw; screenshots in
  `.local/create-95/shots/<id>/` (name the files you looked at and what they show vs Create).
- `run.py` / `player.py` scenarios and their result against the Java oracle.

## Not checked, or not done
- What is missing, stubbed, or only read in code. Be plain about it.

## Engine requests
- Entries this package added to `.local/create-95/ENGINE_REQUESTS.md`, and the workaround in use.

## Notes for later packages
- Data keys, hooks, files another package will read or extend.
```

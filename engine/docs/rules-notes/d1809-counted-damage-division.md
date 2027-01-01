# D-1809 Divide a triggered damage amount among any number of targets

See [CR 107.1c, 601.2c–d, 603.3d and 608.2b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[division](d174-division.md) and [dividing X](d1039-variable-x-division.md).

- Count controlled permanents of the specified type as the ability
  goes on the stack. Any number includes zero. Each chosen target
  needs a positive share. Allocate the entire total when choosing
  one or more targets. A lone target receives the entire amount.
- Keep the announced shares on the stack. Later changes in control
  or in the number of matching permanents do not resize them.
  Recheck legality and lose an illegal target's share.
- Limit this path to a single targeted damage instruction with
  matching amount, division and maximum. Require a supported
  damage recipient and a simple current permanent count controlled
  by the player. Reject unmatched limits or optional allocations.

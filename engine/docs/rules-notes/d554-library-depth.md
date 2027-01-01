# D-554 — Grouped targets in their owners' libraries

See [CR 401.4 and 401.7](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[opponent slots](d552-opponent-targets.md) and
[placement in a library](d256-library-choice.md).

* CR 400.3, 401.4, 401.7. A permanent put into its owner's library
  goes to the specified depth, or the bottom if that library is
  too short. An owner receiving several cards at the same depth
  orders that group. The opponent who controlled it need not be the owner.

Forge ChangeZoneEffect processes the targets selected by the group.
LibraryPosition is a zero-based distance from the top.

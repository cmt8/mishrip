# D-1557 Large optional target groups and toughness on the controller's turn

See [combat assignment](d273-combat-assignment.md),
[CR 115.3, 510.1a, 601.2c, 603.3d, 608.2b,h and 611.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Put an attack trigger on the stack with zero through the printed
  maximum number of different legal targets. A single announcement can
  name both attacking and defending creatures. Check legality again
  when resolving. Effective target counts can exceed ten without
  expanding the script into one instruction per possible target.
- A hand-size modifier uses the controller's hand at resolution. Apply
  the same calculated modifier to all legal targets until end of turn.
- A rule about assigning combat damage using toughness on your turn
  applies to every qualifying attacker and blocker while the source
  is in play and the turn is its controller's. This changes neither
  power nor noncombat damage.
- Limit large fixed ceilings to a single optional group on triggered
  temporary creature stat modifiers. Keep other shapes blocked.

Tests in `forge_bounded_pump.rs`.

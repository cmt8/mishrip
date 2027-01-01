# D-799 — Limit the announced X by the number of players

See [casting](601-casting-602-activating-605-mana.md),
[announcing X](d546-exact-x-target.md),
[revealing until](d089-ward-dig-until.md) and
[Forge announcement bounds](../forge/script-format.md).

- CR 107.3a, 601.2b, 601.2f–h, 800.4a (2026-11-06). Count
  all players still in the game, including the caster. The
  announced X cannot exceed this count or exceed what can be paid.
  Zero is allowed. Apply all other casting restrictions.
- CR 707.10, 608.2c, 701.20. A copy retains the announced X.
  A later player loss does not change it. Reveal cards only
  through the Xth match, or until the library runs out. For
  X equal to zero reveal nothing. Apply the printed destinations
  to matching cards and the remaining cards separately.

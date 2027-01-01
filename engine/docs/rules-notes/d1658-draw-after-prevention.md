# D-1658. Both players draw after combat damage prevention

See [CR 121.2a,c, 615.5, 615.6 and 615.12](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06) and the [Assassin's Creed release notes, page 24](https://media.wizards.com/2024/downloads/ACR_Release_Notes_l743nDdwuot4/EN_MTGACR_ReleaseNotes_20240418.pdf#page=24).

- A granted replacement ability refers to the creature with the ability.
  Its controller can differ from the player who granted the ability.
- For combat damage to a player, take half of the would-be damage,
  rounded down. Apply the prevention at the event, then apply the
  extra instruction before checking state-based actions.
- The release notes confirm that the draw instruction still applies
  when the damage cannot be prevented. It does not measure the damage
  actually prevented.
- The creature's controller and the affected player each draw in turn
  order starting with the active player. Preserve each player's entire
  draw instruction before handling the individual draws.

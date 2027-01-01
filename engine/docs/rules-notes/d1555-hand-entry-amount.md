# D-1555 Limit a hand entry to the triggering damage

See [triggered damage amounts](d853-damage-to-that-player.md),
[Forge zone changes](../forge/effects.md) and
[CR 120.4, 603.2, 608.2 and 614.12](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- One or more matching sources hitting a player together give one
  trigger for that player. Sum only actual damage to that player from
  those sources. Damage to another player creates a separate trigger.
- Check the current hand on resolution. A permanent card may enter
  directly, with its normal entry replacements. No casting or land
  play occurred. Only the selected card becomes public.
- The pinned Forge `ChangeZoneEffect` reads `Origin`, `ChangeNum` and
  `Mandatory` for the hidden selection. Accept the extra `ChoiceZone`
  and `Amount` only as matching single-card hand annotations.

Tests in `forge_damage_hand_entry.rs`.

# D-1610 Play one chosen card exiled from a target opponent

See [choosing an exile](d968-chosen-exile.md), CR 106.7, 305.2,
400.7, 406.3, 601.2, 608.2b–d, 611.2a and 700.2.

- Choose the mode and opponent as the spell is cast. If the opponent
  becomes illegal, do not exile any cards. If only the untargeted
  choice is pending, it belongs to the caster.
- Exile the available top cards face up. Choose one if possible.
  Only that actual card may be played from exile. Leave the others
  there. Other cards in exile are not candidates.
- The permission expires at the end of the caster’s next turn. It
  covers ordinary land plays and spells under normal timing and cost
  rules. Permission to spend mana as any color does not satisfy a
  requirement for colorless mana.

Tests in `crates/harness/tests/forge_chosen_opponent_exile.rs`.

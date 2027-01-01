# D-2115 — Payments and copies by a target or its controller

[CR 115.4, 118.12, 608.2b–d,h, 707.10, 707.10c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-477](d477-copy-controller.md).

- A single mixed target identifies a player directly or via a
  targeted permanent’s current controller. Use last known information
  after the permanent leaves. A battle’s protector need not be its
  controller. Recheck target legality as resolution starts.
- The spell checks the target, independent of the damage actually
  dealt. Payment, copying and choosing new targets are three separate
  decisions. The payer remains the copier through payment, even if
  spending mana changes control. One may pay without copying.
- The copy appears on the stack under that player’s control. It may
  itself be copied. An unchanged target may be illegal and a new one
  must be legal for the copy. A copy is not cast.
- Reviewed discrepancy per [D-250](d250-reviewed-imports.md).
  [Chain Lightning](https://m.mtg.wtf/card/vma/153/Chain-Lightning)
  and [Chain of Plasma](https://m.mtg.wtf/card/ons/193/Chain-of-Plasma)
  both allow declining the copy after paying. Forge’s
  `CopySpellAbilityEffect` requires `Optional` for this choice.
  Pin the missing field to each complete source and wording pair.
  Reject unguarded recursive copies in ordinary translation.

Invented games in `tests/forge_targeted_player_or_controller.rs`.

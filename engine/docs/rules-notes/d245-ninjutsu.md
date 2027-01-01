# D-245 — Ninjutsu and commander ninjutsu

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [entering combat](d107-enters-attacking.md), [reveals](400-hidden-information.md),
[spell and ability copies](707-spell-copies.md) and [Forge keywords](../forge/triggers-statics-replacements-keywords.md).
Tests in `crates/harness/tests/forge_ninjutsu.rs`.

- CR 702.49a,d, 602.2, 903.8. Activate from hand. Commander ninjutsu
  also works from the command zone. This is an ability. Neither the
  casting cost nor the additional cost for previous commander casts
  applies. Pay the indicated cost and return an unblocked attacking
  creature you control to its owner's hand. The return is a cost and
  does not target. Apply replacements normally.
- CR 702.49b, 602.2a, 701.20a–c. A card activated from a hand is revealed
  at announcement and stays revealed until the activation leaves the
  stack. The same card can be revealed again for another activation.
  A copied ability has not been activated. CR 707.10 copies its source
  and cost choices.
- CR 509.1h, 508.4d, 511.3. Attackers become unblocked after blockers
  are declared. A blocked attacker remains blocked if all blockers
  leave. An attacker put into combat after that declaration is
  unblocked. This status lasts through the end-of-combat step.
- CR 702.49a,c,d, 400.7. Only the original object still in its original
  zone can enter, even if the same card has returned to that zone.
  It enters tapped, attacking the same player, planeswalker or battle that
  the creature returned as the cost was attacking. Keep that choice
  separate from the live attackers.
- CR 508.4–4d, 506.3. If the specified defender or planeswalker is
  no longer eligible, the permanent still enters tapped outside combat.
  A creature entering attacking generates no declaration trigger.
  See `forge_siege.rs` for attacking a battle. See
  [D-1551](d1551-hand-ninjutsu.md) for ninjutsu granted to other cards.

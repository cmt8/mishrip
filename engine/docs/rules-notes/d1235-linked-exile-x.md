# D-1235 — An X activation targeting a linked exiled card

[Comprehensive Rules 107.3a, 202.3, 400.7, 601.2b–c, 602.2b,
607.2a, 607.3, 608.2b, 610.3 and 708.9](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
effective November 6, 2026. See also
[per-opponent choices](d552-opponent-targets.md) and
[linked temporary exile](d1203-linked-attackers.md).

- For each opponent choose up to one qualifying permanent they
  control. Recheck that restriction on resolution. The original
  permanent must still be present for the exile to occur. Track
  the actual cards exiled through this ability separately from
  the duration that returns them when that permanent leaves.
- Choose X before choosing the target card in exile. Only the
  printed pair on that permanent supplies the link. Compare X
  to the card's mana value in exile. Tokens cannot supply a card.
  A previously face-down creature can now be a face-up instant.
- If the sole target becomes illegal, do not gain life. Otherwise
  follow the move instruction, then gain the announced amount.
  A card returned or moved this way is a new object.

## D-250 review

The local Oracle record for Bronzebeak Foragers permits any card
exiled by that ability. The pinned script restricts the activation
to permanent cards. [Forge's card test](https://github.com/Card-Forge/forge/blob/master/forge-game/src/main/java/forge/game/card/Card.java)
checks whether the card is in play or has a permanent type. This
excludes, for example, a manifested instant after exile. Correct
only that filter on matching source and Oracle fingerprints. Keep
the narrower filter unsupported on other scripts.

Invented games in `tests/forge_linked_exile_x.rs`.

# D-130 — Exiling cards and permanents as a cost

Checked against the [Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Existing extracts cover [CR 118.3, 118.12, 601.2 and 602.2](601-casting-602-activating-605-mana.md),
[118.9d](118.9-alternative-costs.md), [400.7](d091-zones.md) and
[701.13a](508-701-attack-triggers-keyword-actions.md).

> 118.11. The actions performed when paying a cost may be modified by effects.

- 118.1, 118.3, 601.2a–h and 602.2b. A player must have resources for the
  whole payment. Choose the cards to exile while paying the cost, after targets
  and mana abilities. These choices do not target. A spell leaves its old zone
  for the stack before its costs are paid. An activated ability leaves its
  source in place. Exclude it only if the cost specifies another card or uses
  that object separately.
- 118.9d. Combine an alternative cost with all additional costs. Reserve any
  required permanents while making mana. A permanent may be tapped for mana
  and then exiled, but sacrificing it for mana would leave nothing to exile.
- 118.11, 118.12, 400.7 and 701.13a. Exiling moves the object to exile and
  creates a new object. Perform these moves through the replacement pipeline.
  The cost stays paid even when an effect modifies the move or the spell fails
  to resolve. A resolution payment is offered only while it can be paid.
- [Forge costs](../forge/script-format.md) and the pinned
  `forge.game.cost.CostExile` use the payer's graveyard for `ExileFromGrave`
  and permanents the payer controls for `Exile`. A semicolon separates
  alternative filters. Each physical card can be chosen once. `CARDNAME`
  identifies one particular object even among others with the same name.
  Hand, graveyard and battlefield are separate requirements.

Gameplay tests live in `crates/harness/tests/forge_exile_costs.rs`.

[Permanent spells](608-resolution.md) enter the battlefield as they resolve
(CR 608.3). An explicit Forge `SP$ PermanentCreature` or `PermanentNoncreature`
can restate the mana cost with additional payments. Preserve the same implicit
resolution as any other permanent, check the face type, and reject parameters
that modify what enters. See [Forge effects](../forge/effects.md).

CR 107.3a and 118.4 (see the casting extracts above). For an additional
cost of exiling X cards, announce X before targets. Zero is legal and
requires no card selection. Only cards matching the filter can bound X,
and the same X must be used in the effect. An instruction to exile an
entire graveyard, including an empty one, requires no choice of cards.
Forge's `CostExile.canPay` treats `All` as payable regardless of size.
Order-dependent payments remain blocked. CR 404.3 would require ordering
simultaneous arrivals in the owner's graveyard.

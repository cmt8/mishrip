# D-543 — Returning a creature with a departure replacement

Rules effective November 6, 2026. See
[the departure and delayed exile rules](d146-unearth.md) and
[replacement effects](614-616-replacement-prevention.md).

* CR 400.7j. A successful return can supply the newly created
  battlefield object to a following instruction.
* CR 614.1a, 614.6. An effect requiring exile instead of leaving
  for any other zone applies to a move to hand, graveyard or library.
  It does not change a move to exile. An instruction that exiles
  and returns can find the card in exile and bring it back as a
  new object without the previous effect.
* CR 603.7b–e. The delayed exile and the departure replacement
  both concern that particular permanent. They continue if the
  source leaves, the controller changes, or abilities are lost.

Forge AnimateEffectBase.java applies LeaveBattlefield separately
from keywords. AiAttackController.java reads the MustAttack SVar
as an AI preference. The rules requirement would be a distinct
static ability checked by StaticAbilityMustAttack.java.

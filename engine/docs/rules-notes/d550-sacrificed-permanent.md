# D-550 — Following the permanent that an opponent sacrificed

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [sacrifices](d176-sacrifice.md),
[resolution](608-resolution.md) and
[the June 15, 2010 rulings](https://mtg.wtf/card/roe/7/It-That-Betrays).

* CR 603.10a, 701.21. Check the controller and token status
  immediately before the actual sacrifice. Sacrificing to pay
  a cost counts. The trigger goes above that spell or ability.
* CR 400.7e, 603.6c. A trigger referring to that card can
  find it only in its first public destination. An exile
  replacement changes the destination. A later move, even if
  followed by a move back, gives it another identity.
* CR 303.4f, 608.2c. Returning an Aura this way requires a legal
  attachment choice by its new controller. The Aura is not cast
  and this choice does not target.

Forge TriggerSacrificed uses the sacrificed permanent as its
triggering object. ChangeZone can then act on TriggeredCard.

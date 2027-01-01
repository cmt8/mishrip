# D-783 — Granting a triggered ability to a spell's target

[CR 113.7–8, 514.2, 603.2e, 603.3, 608.2b,h, 611.2, 613.1f, 701.26](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[layer six](613-layers.md) and [damage sources](d334-damage-sources.md).

* A spell can grant abilities until end of turn to the permanent
  it targeted. This effect remains on that same permanent until
  cleanup or a zone change. Untapping a creature that was already
  untapped does not prevent later instructions.
* When that permanent becomes tapped, its ability triggers.
  Its controller puts the granted ability on the stack and chooses
  targets at that point. A target range beginning at zero allows
  the controller to select none.
* Resolve damage from the creature with the granted ability. Check
  its power and abilities when the instruction resolves, using
  last known information if it left. This matters for lifelink.
* Forge EffectEffect retains the target identified by RememberObjects.
  Its continuous static can add keywords and a trigger to precisely
  that object. Read the granted trigger in the permanent's context,
  where Self denotes the permanent.

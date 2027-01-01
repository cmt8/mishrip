# D-394 — Split second

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Paraphrases of CR 702.61a–c, with [resolution](608-resolution.md)
and [copying](707-copies.md).

* While any spell on the stack has split second, no player may
  start another cast or activate a nonmana ability. This includes
  activations from other zones, such as cycling, and casting
  directed by a resolving trigger (CR 101.2, 601.3, 608.2g).
  Multiple instances impose the same restriction.
* Players still get priority. Mana abilities and special
  actions such as turning a permanent face up remain
  available, subject to other restrictions. A special action
  conditioned on the ability to start casting a spell can still
  fail that condition.
* Triggered abilities trigger, go on the stack, and resolve as
  usual. A triggered counter can counter the spell. Copying a
  spell directly does not cast another spell (CR 707.10).
  A copy with split second contributes its own restriction.
* Check all spells, including any spell below a trigger or copy.
  The ability no longer restricts players once the spell leaves
  the stack. A permanent on the battlefield with the same keyword
  imposes no restriction.

Forge's MagicStack.isSplitSecondOnStack scans spells, and Spell,
Ability and AbilityActivated consult that result. The restriction
on casting and the exception for mana abilities can be checked in
the corresponding player rules here.

For a static grant to instant and sorcery spells, use the current
controller of the spell and of the granting permanent (CR 109.5).
The granted ability only functions on the stack. It changes
neither a cost nor a permanent that a spell becomes (CR 400.7b,
601.2f and 702.61a).

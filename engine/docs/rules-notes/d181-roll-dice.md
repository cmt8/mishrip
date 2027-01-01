# D-181. Rolling dice

Current [Comprehensive Rules (2026-11-06)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
lines 4553–4572, together with [603](603-triggered-abilities.md),
[608](608-resolution.md) and [D-180](d180-flip-coin.md).

* **706.1, 706.1a–b.** A dN has “N equally likely outcomes, numbered
  from 1 to N”. Digital rolls may substitute under the same odds.
  Generate each die independently from the replayable random stream.
* **706.2, 706.2a–b.** The natural result is the face of the die.
  A modifier affects the result, never the natural face. Optional,
  paid, competing and reroll modifiers require explicit handling.
* **706.3a–c, 706.4, 608.2b–d.** The roll, its modifiers, instructions
  based on it and the associated results table are “all part of one
  ability”. A table entry is neither a trigger nor another spell.
  Process the matching entry and its subchain before the ordinary
  continuation. An uncovered value may have no effect. Rolling again
  requires preserving the original dice and modifiers.
* **706.5–7.** Doubles, ignoring rolls (including the choice on a
  tie) and the planar die each require distinct handling. None is
  inferred for an ordinary numbered die.
* **603.2c, 603.3.** A trigger counting rolls separately receives an
  occurrence for each matching die. A trigger for one or more dice
  receives one per batch. Both wait until resolution finishes.

Forge evidence: docs/forge/effects.md, RollDiceEffect.rollDiceForPlayer,
rollDice, resolveSub, TriggerRolledDie and TriggerRolledDieOnce in
the local Forge cache. Defaults are one d6. Evaluate ranges inclusively,
use Else only if no range matches, and bind ResultSVar to the aggregate
in this resolution. Test invented cards in forge_roll_dice.rs, including
natural and modified results, replay, triggers, continuation scope,
target legality and rejection of ambiguous or unsupported forms.

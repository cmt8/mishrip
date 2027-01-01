# D-427 — Removing creatures from combat

Rules effective November 6, 2026. See [current combat roles](d202-combat-relations.md),
[declarations](d260-declarations.md), [priority in combat](603-triggered-abilities.md)
and [resolution](608-resolution.md).

* CR 506.4 and 509.1g–h. A creature removed from combat stops
  attacking or blocking. The attacker remains blocked if its last
  blocker leaves. Neither creature forgets having been declared.
  Tapping or untapping alone does not remove a creature.
* CR 510.1, 511.1 and 511.3. Only creatures still in combat assign
  combat damage. A creature can remain attacking during the end of
  combat step. Removing it then cannot undo damage already dealt.
* CR 608.2b–c, 400.7. Check attacking or blocking target
  restrictions as the ability starts resolving. A later instruction
  of the same ability still affects that same object if it stays in
  play, even though it ceased attacking during the first instruction.
  A different ability resolving later checks target legality afresh.

Forge RemoveFromCombatEffect.java checks zone and object identity.
Its distinct options for remembering removed cards and making an
attacker unblocked are outside this instruction.

[CR 508.8 and 509.1g](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [510.1c–d and 510.4](506-511-combat-keywords.md) also require:

* Do not skip the declare blockers and combat damage steps if all
  attackers left combat after being declared or entering attacking.
* A blocker remains a blocking creature after the attacker leaves.
  It assigns no damage without an attacker, but its first strike
  can still establish a second combat damage step.

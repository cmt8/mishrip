# D-702 — Auras on players and attacking the enchanted player

Read with [CR 303.4a–i, 701.3, 704.5m](d114-attach.md),
[CR 508.1, 508.3, 508.4, 608.2h](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [2017 rulings on Curse of Opulence](https://mtg.wtf/card/c17/24/Curse-of-Opulence).

* An Aura spell targets the player it will enchant. Check target
  legality at announcement and resolution. If an Aura enters another
  way its controller chooses a legal host without targeting, which
  permits a player with hexproof. Protection also prevents enchantment.
  Recheck attachments during state-based actions, including when a
  player leaves the game. The Aura's controller and host are separate.
* A declaration directly attacking the enchanted player triggers the
  ability once regardless of how many creatures attacked. Ignore
  creatures attacking a planeswalker or entering already attacking.
* The ability's controller gets the first effect. Each opponent still
  attacking that player at resolution gets the second. Check current
  attackers of the player, even if the original Aura has left. If the
  attacker controls the ability or the last attacking creature left,
  the ability's controller still gets the first effect.

Forge TriggerAttackersDeclared filters AttackedTarget on declaration.
The follow-up TokenOwner or Defined player expression checks the
current attackers during resolution.

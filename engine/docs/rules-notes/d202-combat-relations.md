# D-202. Defending players, attackers and blockers

[Comprehensive Rules (2026-11-06)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
lines 1775–1799, 1865–1868, 1898–1906, together with
[declarations](508.1-509.1-declarations.md),
[attacker triggers](d128-attackers.md),
[combat keywords](506-511-combat-keywords.md) and
[resolution](608-resolution.md).

* **506.2a, 508.1b, 508.5–5a.** With several opponents, the
  defending player for a particular attacker is the one it attacks
  or the controller of the planeswalker it attacks. Retain that
  player even if the attacker leaves combat. A trigger referring
  to an attacker uses that attacker's defender, including when
  an Equipment or Aura supplied the trigger.
* **506.4a–d, 509.1g–h.** A tapped blocker remains a blocker.
  Removing a blocker ends its relationship to the attacker, even
  if the attacker stays blocked. An attack on a planeswalker that
  leaves combat does not become an attack on a player.
* **508.1, 508.3, 603.2.** Count the qualifying attackers as
  declared for a single declaration trigger. This excludes
  creatures entering attacking and persists if an attacker leaves.
  The Forge TriggerAttackersDeclared implementation filters the
  Attackers object list by ValidAttackers.
* **601.2c, 603.3d, 608.2b–h.** Require the relationship and every
  other target restriction at selection and as resolution starts.
  An instruction affecting or counting creatures blocking a
  particular attacker uses the current set when it is performed.

Invented gameplay and refusal cases in forge_combat_relations.rs.

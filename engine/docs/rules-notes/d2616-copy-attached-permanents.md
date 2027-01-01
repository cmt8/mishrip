# D-2616. Copying nontoken permanents attached to an attacker

[CR 301.5, 303.4i, 400.7, 508.3a, 608.2c, 608.2h, 700.9, 701.3b, 701.10e, 707.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Modern Horizons 3 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes).

- Test the attacker's modified status when it attacks. Equipment counts
  regardless of controller. An Aura alone qualifies it only if the
  attacker's controller controls the Aura. Any counter qualifies it.
  The effect refers to that attacker, without targeting.
- At resolution, double each current kind of counter through normal
  placement and replacement. Then inspect nontoken permanents currently
  attached to that object, regardless of their controllers. If the
  attacker departed, use its last known Equipment identities still on
  the battlefield, as in [D-1034](d1034-source-equipment.md). A new
  object after a zone change is not the original attacker. A token can
  qualify the creature as modified but cannot itself be copied here.
- The ability's controller creates one copy of each model, using its
  copiable values. Check the prospective Aura's enchant restriction
  under that controller before creating it. If it cannot legally attach,
  create no such Aura and offer no other host. An Equipment copy
  enters unattached if it cannot equip that creature.

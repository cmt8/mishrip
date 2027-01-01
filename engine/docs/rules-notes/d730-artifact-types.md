# D-730 — Setting an artifact and its subtype

Read [CR 205.1a, 205.3, 205.4, 613.1, 613.6 and 611.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the release notes for
[Phyrexia](https://magic.wizards.com/en/news/feature/phyrexia-all-will-be-one-release-notes)
and [The Lost Caverns of Ixalan](https://magic.wizards.com/en/news/feature/the-lost-caverns-of-ixalan-release-notes).

* When an object becomes a Treasure artifact, replace its card types
  and the old artifact subtypes, including Equipment and Food.
  Remove other subtypes that no longer have a parent type. Preserve
  other characteristics such as color, name, mana value and
  supertypes. Counters and marked damage stay on that object.
* This is a layer 4 change. Losing abilities and gaining the
  specified mana ability take effect in layer 6 in that order.
  Treasure alone gives no mana ability to a permanent.
* A permanent-duration effect continues after its source leaves.
  An Aura's ability lasts only while that static ability applies.
  A return after a zone change is a different object.
* A tap ability of an object that is no longer a creature can be
  used even if its controller just acquired that permanent.
  Sacrifice and tap costs remain payable only by its controller.

Forge uses RemoveCardTypes with Types on Animate, or AddType on a
continuous effect. An explicit RemoveArtifactTypes for the same
replacement has identical meaning.

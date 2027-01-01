# D-1203. Create attacking copies of linked exiled cards

[CR 111.8, 400.7, 508.4, 603.7, 607.2a, 607.3, 610.3b–c,
701.21a, 707.2, 707.8a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06) and the [Tarkir Dragonstorm release notes](https://magic.wizards.com/en/news/feature/tarkir-dragonstorm-release-notes).

- An optional target is chosen as the entry trigger goes on the
  stack. A source already gone does not exile anything. A token
  exiled this way ceases to exist. Cards return as new objects when
  the permanent leaves, without using the stack.
- At attack trigger resolution, each remaining card from the
  linked exile ability supplies its own copiable values, ignoring
  earlier battlefield modifications. For each such card create one
  tapped token per opponent. Apply token replacements and entry
  effects, then check which tokens can actually attack.
- Each creature enters attacking the corresponding player. Neither
  a planeswalker nor a battle can be chosen in their place. These
  creatures were never declared as attackers. Copies of noncreature
  permanents still enter tapped.
- At the next end step of the attack trigger's controller, the
  delayed trigger asks that player to sacrifice the tokens it made.
  It affects only those still present and controlled by that player.
  It does not depend on the source or the exiled cards remaining.

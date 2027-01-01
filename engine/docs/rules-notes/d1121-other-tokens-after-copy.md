# D-1121 — Excluding new copies from a later token sweep

CR 400.7j, 608.2b–c, 614.6, 616.1g, 707.2 and 707.9. See
[Foundations release notes, Abyssal Harvester](https://magic.wizards.com/en/news/feature/foundations-release-notes).

* Check the graveyard target and its arrival history on announcement
  and resolution. An illegal sole target prevents the entire chain.
  A successful exile gives the next instruction a new object to copy.
  Its extra creature type is a copiable exception.
* Evaluate “other ... tokens you control” after creating the copy.
  The token creation event includes the copies a doubler produces.
  Keep every token from that event and exile all older matching tokens
  controlled by this player, regardless of their source.
* There are two local sets of objects here. Only the exiled card is
  available to copy. The final filter checks tokens on the battlefield,
  so it cannot mistake the exiled card for one of those tokens. No
  later instruction may observe this combined set.

Tests in `forge_other_tokens_after_copy` exercise both players' tokens,
nontokens, this-turn arrival, double creation, copiable values and
an illegal target.

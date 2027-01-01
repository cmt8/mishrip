# D-577 — Play the cards a replacement effect exiled

See [CR 108.4, 118.9, 400.3, 400.7, 607.2b, 614.6, 616.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Duskmourn release notes](https://magic.wizards.com/en/news/feature/duskmourn-house-of-horror-release-notes)
on Valgavoth, Terror Eater.

* Test ownership to decide whose graveyard the card would enter,
  then control in the prior zone to exclude a spell or permanent
  controlled by the ability's controller. A discarded or milled
  card has no controller. A token or spell copy is not a card.
* Link a card only if this replacement was applied and it actually
  reached exile. Preserve the initiating cause, such as a discard.
  An unrelated card in exile or a later visit to exile has no link.
* The permission follows control of this permanent. It lasts only
  during the controller's turn and retains normal timing and land
  limits. Spells require the alternative payment, life equal to the
  chosen face's mana value. X is zero and additional costs still apply.

Forge Moved uses ValidLKI and ChangeZone on ReplacedCard. Its
MayPlay permission selects ExiledWithSource and names a life price.

# D-792 — Copy every creature controlled by a target player

See [CR 707.2, 707.5, 707.9](707-copies.md) and
[CR 111.2, 115.1a, 608.2b,h](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* The spell targets one player. The player can have no creatures
  and creatures with shroud are included. Recheck the player on
  resolution. Determine the matching creatures and their
  controllers then, before creating any copies.
* The spell's controller creates the tokens. Copy the copiable
  values of each original, excluding counters, attachments and
  ordinary control-changing effects. Entry replacements and
  triggers see the resulting batch.
* Forge CopyPermanentEffect uses the Defined cards as copy models
  while TargetedPlayerCtrl looks up the player selected by the
  spell. Limit the combined target and definition to this binding.

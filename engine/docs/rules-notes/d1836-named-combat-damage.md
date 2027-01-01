# D-1836 Track combat damage by creature name across turns

[CR 201.2, 510.2, 603.2, 608.2h and 707.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-768](d768-combat-history.md) cover the source and damage event.

* A name identifies every creature with that name. A copy or another
  object with the same name can supply the hit. The source need not have
  its printed abilities when it deals the damage.
* Use the source's characteristics before the simultaneous damage batch.
  Only positive combat damage actually dealt to a player counts.
  Record a player once per name for the entire game. Public views expose
  the actual hits without listing names that have never dealt damage.
* The static Forge marker is bookkeeping. Only the end-step ability
  triggers. Determine opponents on resolution, using the current amount
  of life gained that turn for the controller's gain-based instruction.
  Later copies, including token copies, consult the same history.
* Validate the literal name, permanent marker, recipient and the end-step
  query together. A different source, threshold, duration or amount stays
  blocked.

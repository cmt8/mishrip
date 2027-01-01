# D-2114 — Life paid toward costs

[CR 118.11, 119.4, 119.4b, 603.2c, 614.12a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Ravnica Allegiance release notes, Font of Agonies](https://magic.wizards.com/en/news/feature/ravnica-allegiance-release-notes-2019-01-16).

- Track each positive payment separately, including entry decisions,
  activating mana abilities, costs of resolving effects and additional
  costs. An offered or declined payment does nothing. An ordinary loss,
  damage or a choice to lose life does not pay life.
- Interpret “that many” as the price satisfied under CR 118.11.
  Preserve the price as the resulting loss goes through replacement.
  The recorded loss and life-loss triggers still see the modified amount.
  An allowed payment of zero causes no loss and places no counters.
- CR 107.4f describes two Phyrexian symbols paid with life as
  paying four life. In the absence of a payment-trigger ruling, read
  the life component of the mana cost as one payment. Keep separate
  life costs of an activation, accepted additional costs and taxes
  distinct (CR 601.2f–h). Lock each targeting tax before mana
  abilities, even if the protected permanent may later leave.
  Older saves in the payment step retain their aggregate target tax.
  A new optional breakdown on the casting frame can change hashes of
  pending decisions. Mixed prices can produce separate life changes.
- Observe the payer at the time the payment finishes. Queue each trigger
  through the normal pending queue. No priority is granted during payment.
  The payment can precede entry of a land or completion of another spell.

Invented games in `tests/forge_paid_life.rs`.

# D-717 — All kinds of counters added to one recipient

Read [CR 122.6, 603.2c, 603.10](d153-counter-triggers.md),
[who puts the counters](d424-counter-sources.md) and the official
[Phyrexia release notes](https://magic.wizards.com/en/news/feature/phyrexia-all-will-be-one-release-notes).

* Count every counter actually added by the specified player in
  the same event on the same permanent or player. Different kinds
  count together. Zero actual counters cannot cause a trigger.
* Simultaneous combat damage from two creatures with toxic under the
  same player's control can put poison counters on one opponent. That
  event makes one trigger for their combined count.
* Separate recipients or successive instructions make independent
  triggers. Include counters on entry and check a recipient filter
  after the event. A trigger about putting counters can care who
  placed them without caring who controls the recipient.

Forge TriggerCounterPlayerAddedAll checks source and recipient
and takes Amount from the size of the counter multiset for that pair.

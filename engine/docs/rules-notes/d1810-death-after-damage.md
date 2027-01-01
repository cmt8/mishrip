# D-1810 Death triggers based on earlier damage

See [CR 120.4, 205.1a, 400.7, 603.10a, 608.2h–i and 707.9](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[damage history](d214-damage-history.md) and
[type replacement when copying](d1056-vehicle-copy.md).

- For damage dealt to permanents, record the source's public
  battlefield identity and the source's controller and creature
  types as the hit occurs. Use its last known characteristics if
  it already left. Sample simultaneous hits before applying changes.
  Prevented damage creates no record.
- Look back when a creature dies. Match the same dealer object or
  the specified type under the ability controller's control at the
  hit. A later change of control cannot move that qualification.
  Several hits by matching dealers still give one trigger per death.
  Clear these facts on the next turn or when the object changes zones.
- A Food copy replaces all card types and subtypes, retains
  supertypes and other copiable values, and can gain an explicit
  activated ability. Copying that token carries the exception
  forward. Counters, marked damage and prior hits do not transfer.
- Restrict these dealer filters to single battlefield-to-graveyard
  death triggers. Reject other scopes and incomplete type replacements.

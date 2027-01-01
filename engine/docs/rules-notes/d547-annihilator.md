# D-547 — Annihilator

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [declarations](508.1-509.1-declarations.md),
[defending players](d270-attack-destinations.md)
and [sacrifice amounts](d164-sacrifice-amounts.md).

* CR 702.86a–b, 508.3a, 508.4. Declaring the creature as an
  attacker triggers every instance of annihilator separately.
  Putting a creature onto the battlefield attacking triggers none.
* CR 506.2, 508.5, 113.7a. Use the defending player associated
  with the attacker, including when it attacks a planeswalker.
  Once triggered the ability continues to exist independently.
* CR 701.21a, 608.2d, 609.3. On resolution the defending
  player chooses the required number of permanents they control,
  or all available if fewer, and sacrifices them together. No
  targeting is involved. A second trigger makes a fresh choice.

Forge CardFactoryUtil.addTriggerAbility assigns the creature an
Attacks trigger and a Sacrifice effect for TriggeredDefendingPlayer,
with the keyword's quantity as Amount.

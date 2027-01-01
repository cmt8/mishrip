# D-2212 — First crew resolution with an exact crew count

See [CR 603.4, 608.2h, 702.122a–e, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[crew resolution](d1760-becomes-crewed.md) and
[Battle for Baldur's Gate release notes](https://magic.wizards.com/en/news/feature/commander-legends-battle-baldurs-gate-release-notes-2022-06-01).

* Count crew resolutions this turn for the permanent, including
  a copied crew ability. A countered crew ability contributed no
  resolution. The first resolution consumes the first occurrence
  even if its crew size was wrong or the trigger was absent.
* Check the number of creatures tapped to pay that particular
  ability's cost. The trigger condition depends on the payment
  already made. Subsequent departures, untaps or other crew costs
  cannot change that count. An ability copy refers to the original
  payment's objects.
* Forge's TriggerBecomesCrewed compares ValidCrewAmount to the
  size of the crew for this event, not a running total or a
  minimum number.

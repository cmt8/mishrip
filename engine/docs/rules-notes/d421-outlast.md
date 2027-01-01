# D-421 — Outlast

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [activation](601-casting-602-activating-605-mana.md),
[payment](d087-tap-costs.md) and [counters](122-counters.md).

* CR 702.107a, 602.1 and 307.5. Outlast is an activated ability
  used at sorcery timing. Pay its cost and tap the permanent as
  part of activation. Put one +1/+1 counter on it at resolution.
  There is no target.
* CR 302.6 and 107.5. Use the tap symbol's rules for creatures
  and ordinary haste exceptions. A creature that is already tapped
  cannot pay the cost.
* CR 113.7a, 400.7 and 613.1f. An ability granted by another
  permanent can resolve even if the grant ends while it is on the
  stack. Its recipient was the source. If that object leaves and
  returns before resolution, its new incarnation gets no counter.

Forge CardFactoryUtil.java expands Outlast to PutCounter on Self
with the keyword's cost, T, CounterType P1P1 and SorcerySpeed.

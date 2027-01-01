# D-214. Damage dealt and received

Comprehensive Rules effective 2026-11-06. See [damage and prevention](d121-damage.md),
[combat keywords](506-511-combat-keywords.md),
[resolution](608-resolution.md), [cleanup and changes of zone](611.2-lasting-effects-615-prevention.md),
[copy effects](707-copies.md) and [phasing](d108-phasing.md).

* **120.3a–e, 120.4b–c, 120.8, 615.6.** Count positive damage
  that happens after prevention and replacements. Infect, wither
  and damage to planeswalkers count even when damage is not marked.
  Loss of life and loss of loyalty by other means do not count.
* **120.6, 514.2, 701.19a.** Regeneration removes damage but
  does not erase the fact that damage happened. End-of-turn
  cleanup removes damage marks. Effects that refer to this turn's
  events still see them throughout that turn.
* **400.7, 608.2b,h, 702.26, 707.2.** Keep history on the
  particular object. Check targets both at selection and on
  resolution. Resolve instructions using current information or
  last known information as appropriate. A new permanent starts
  with no such history, including a copy. Control changes and
  phasing preserve the object and the players it damaged.
* **611.3a, 613.1f.** A static ability asking if its source
  has dealt damage yet uses that permanent's entire history.
  Abilities referring to the current turn ignore earlier turns.

Tests use invented cards in forge_damage_history.rs.

**601.2c, 608.2b,h.** See [several targets](d113-several-targets.md)
and [object conditions](d119-object-conditions.md). With up to one
target, no announced target leaves the condition without an object.
It cannot satisfy a later condition, even one asking for the absence
of damage. Choosing the target and losing it before resolution makes
the whole spell or ability fail to resolve if no legal targets remain.
A destruction during resolution can still be followed by a test of
that permanent's last known history.

# D-234. Conditions on the source permanent

Comprehensive Rules effective 2026-11-06. See
[source filters](d138-filters.md), [counters](d105-counter-filters.md),
[qualified static effects](d125-qualified-statics.md),
[combat](506-511-combat-keywords.md), [resolution](608-resolution.md),
[transform](701.27-transform.md) and [damage](d214-damage-history.md).

* **602.1b, 602.2b, 602.5.** Activation restrictions apply to the specific
  source when announcing the activation. Another qualifying permanent
  cannot enable it. An activation that was legal can resolve after its
  source no longer matches.
* **608.2c,h, 122.1.** When an instruction asks how many counters
  are on the source, read the amount then, after earlier instructions.
  If it has left, use its last known information. The test for a
  positive number of matching copies of this object is the test of the
  object itself. References to it cannot affect the object it became
  after moving (400.7).
* **611.3a, 613.1, 613.6.** A continuous effect can qualify the
  permanent it applies to by an additional property. Determine that
  property at its first layer. An effect already started continues on
  the same permanent in later layers.
* **509.1b, 509.2.** Determine restrictions on blocking as blockers
  are declared. If the attacker must be enchanted, alone, or have
  specific counters, check its current state. Removing a restriction
  later does not allow a new declaration.
* **120.4, 603.2, 603.4, 615.1a.** A prevention effect checks the
  source before the damage happens. A trigger checks the combat
  damage actually dealt. A separately specified condition in its
  instruction checks again on resolution.

Tests in forge_self_branches.rs use invented scripts.

# D-551 — Granting annihilator during a control change

Rules effective November 6, 2026. See [annihilator](d547-annihilator.md),
[control](303-auras-613-control.md) and
[temporary changes](d310-animate-loss.md).

* CR 611.2a, 611.2c, 613.1b,f, 613.4b. Keep the same chosen
  object throughout the control change, untap and temporary
  keyword grants. A following change to base power and toughness
  applies to that same creature. The duration governs each grant.
* CR 603.3a, 702.86. The attacker has the granted ability. The
  controller at the time of attack controls its trigger, independently
  of the source of the grant.

Forge ControlGainEffect.java grants AddKWs to affected objects and
uses LoseControl to govern the control effect separately.

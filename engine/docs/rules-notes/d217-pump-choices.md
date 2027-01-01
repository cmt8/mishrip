# D-217. An ability chosen on resolution and a delayed sacrifice

Comprehensive Rules effective 2026-11-06. See [choosing on
resolution](d113-choose-one.md), [continuous effects](d216-pump-duration.md),
[several targets](d113-several-targets.md), [riders](d118-riders.md)
and [earlier targets](d212-parent-target.md).

* **601.2c, 608.2b–d, 700.2.** Choose the target first. The
  controller chooses one of the listed keywords on resolution,
  after determining the spell or ability still has a legal target
  when required. One choice applies across the whole set.
* **611.2c, 613.1f, 514.2.** Every qualifying permanent at the
  time of this instruction gains the chosen keyword. Cleanup ends
  the change. Creatures that enter later do not gain the ability.
* **603.7a–e, 701.21a.** A Pump can consist solely of scheduling
  a delayed sacrifice. Track the particular permanent for the
  next end step and require the player to control it to sacrifice it.

Forge PumpEffect chooses the keyword once for the activator, from
the comma-separated list. Tests in forge_pump_choices.rs.

**400.7j, 603.7c.** See [earlier targets](d212-parent-target.md).
When an earlier instruction of the same spell or ability puts a
targeted creature card onto the battlefield, the following change
and its delayed sacrifice can both find that new object. A further
zone change breaks that link.

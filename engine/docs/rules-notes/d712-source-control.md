# D-712 — Control lasting while the source is controlled

Read [CR 611.2b](611.2-lasting-effects-615-prevention.md),
[CR 613.1b, 302.6](303-auras-613-control.md),
[CR 702.26f](d108-phasing.md), [Roil Elemental rulings](https://mtg.wtf/card/sld/155/Roil-Elemental)
and [the Mind Flayer release notes](https://magic.wizards.com/en/news/feature/adventures-forgotten-realms-release-notes-2021-07-09).

* Start the control effect only if the ability's controller still
  controls the original source on the battlefield at resolution.
  Its last known controller does not satisfy that test.
* The effect's timestamp matters even if that player already controls
  the target. Subsequent control effects can supersede it. On expiry,
  apply all remaining effects to determine the current controller.
* Losing control of the source ends the effect. It does not resume
  on regaining control. Leaving the battlefield or phasing out also
  ends it. Merely losing the ability does not.
* An effect ending can end another effect by changing control of
  its source. Observe the resulting control changes before priority.

Forge ControlGainEffect checks LeavesPlay and LoseControl on resolution
and registers expiration on the source for each condition.

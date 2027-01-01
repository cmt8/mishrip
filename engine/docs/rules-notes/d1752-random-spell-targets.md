# D-1752 — Gain a spell, copy it and reselect its targets at random

[Modern Horizons 2 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-2-release-notes-2021-06-04),
Chef's Kiss, and CR 115.3, 115.7e, 115.9b–c, 608.2b and 707.10.

* At announcement and on resolution, a spell must target one distinct
  player still in the game or one distinct permanent still on the
  battlefield. Repeated instances of the same target qualify, including
  on one's own spell. An illegal target is still a target.
* Gain control, then copy with unchanged targets. Neither operation casts
  the spell. The copy initially targets the original targets, before
  reselection. A prohibited copy does not stop the original's reselection.
* After the copies, use the new controller for target legality. For every
  occurrence on the original and each copy, sample independently from
  eligible targets. The prior target remains in the draw if legal. Exclude
  yourself and your permanents. When no candidate remains, keep the old
  target even if it is no longer legal. Recheck legality normally when
  the spell itself resolves.
* Preserve the modes, actual number of targets, allocation, and target
  ordering. Use the existing target rules, deterministic game RNG and
  target-change action so a newly targeted object can trigger normally.
  Copy multipliers use the existing extra-copy choices before reselection.

The Forge restriction on players and permanents describes which targets
are excluded in those categories. A spell with a broader target domain
may still select another legal object outside the battlefield, as neither
exclusion applies there.

D-250 correction. The pinned Forge whitelist on Chef's Kiss actually
omits all nonpermanent object alternatives. Extend it to those objects
only for the reviewed source and wording. A raw whitelist with just
players and permanents remains blocked. Both pins must match.

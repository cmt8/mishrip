# D-1120 — Resolution choices on one optional target

CR 601.2c, 603.3d, 608.2b–d and 700.2 (2026-11-06). See also
[D-113](d113-choose-one.md) and [D-985](d985-optional-counter-placement.md).

* The controller announces the optional target when the ability goes
  on the stack. The instructions share that one target. They are
  alternatives in a sentence, so the controller chooses between them
  on resolution. Opponents can respond to the target before that choice.
* No selected target means the ability can resolve, but “put your
  choice of ... on up to one target ...” offers no placement decision.
  One target which is now illegal stops the entire ability.
* An effect that prohibits putting a particular kind of counter makes
  that placement impossible. Check each instruction at the decision,
  skipping the decision entirely when none can happen. A replacement
  that modifies a possible placement still applies as usual.

Tests in `forge_optional_target_choice` exercise a granted ability and
a legal opposing target, both branches, no target, target removal and
prohibitions.

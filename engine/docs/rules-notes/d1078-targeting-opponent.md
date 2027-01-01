# D-1078 Countering a spell or ability that targets you or a permanent

[CR 115.3, 115.7, 601.2c, 603.2c, 701.6 and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

Choosing a target twice for one spell produces one occurrence for that
target. Choosing you and a permanent you control produces two. Match new
targets when changing targets or copying a spell. Only the opposing
controller of the spell or ability pays. If they decline, attempt to
counter the observed stack object. Removing the watcher does not change
which spell or ability was observed.

Forge's `TriggeredSourceSA` and `TriggeredSourceSAController` point
at the targeting spell or ability and its controller. Keep these
distinct from `TriggeredTarget` of a trigger concerned with a permanent.
Require explicit opponent source and battlefield filters. Exercise
positive and negative cases in `forge_targeting_opponent`.

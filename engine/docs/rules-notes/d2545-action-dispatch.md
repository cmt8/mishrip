# D-2545. Keep mutation dispatch separate from the rules it invokes

This is a structural change. The existing rules for each action and
their tests continue to apply. In particular, CR 400.7 zone changes,
CR 603 trigger detection, CR 613 layers and CR 614–616 replacement
processing keep their current ordering and suspension boundaries.

All game mutations continue through the public actions API. The
batch entry point invalidates the layer cache once before dispatch.
Its match remains exhaustive. Helper modules receive only the values
used by the corresponding action. They do not start a second action
or invalidate the cache a second time on behalf of the dispatcher.
Nested actions already present in a rule keep their own boundaries.

Check the old and new Rust syntax trees for identical match patterns,
guards, argument values, helper bodies and statement order. Run the
workspace checks and compare both seeded plays for every previously
supported ranked card, including the final state and event hashes.

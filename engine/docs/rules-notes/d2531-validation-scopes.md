# D-2531 · Separate card, grant and ability validation scopes

This is an internal reorganization of the same semantic checks. A
printed ability and a quoted ability can use the same numeric index
with different meanings. Keep the role with the index throughout the
checks. Keep the facts gathered for the whole card immutable as each
ability is checked. Reuse the same borrowed rule index for all checks
of one ability. Preserve the order of diagnostics and the existing
early exits, including those for invalid quoted grants.

Compare the full catalog and negative fixtures before and after the
extraction. No change is intended to serialized data, player decisions
or game rules.

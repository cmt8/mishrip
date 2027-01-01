# D-2191 — Freeze the variant IDs that participate in replay hashes

[D-007](../decisions.md#d-007-stable-hashing-for-golden-tests-m0)
defines the canonical serializer. A derived enum uses its ordinal
even when its JSON representation names the variant. Inserting
or moving a variant can therefore change the event or state
hash of an existing game without affecting JSON decoding.
[Optional fields](d2190-counter-recipient-shape.md) can also
change a hash when the field is skipped.

Keep an ordered prefix for each serialized enum in the two rule
crates. Pin wire names, variant kinds, tuple sizes, and named fields in order.
Allow additions at the end. Verify the old prefix before
recording new entries. A genuine incompatible change requires
a reviewed format decision, accounting for old files and hashes.
The integration test uses `syn` to read Rust declarations. This
test-only dependency stays outside the production engine. The
manifest adds nothing to saved games.

This guard complements the recorded games in [the test plan](../spec.md).
It does not detect semantic changes, field type changes of the same
arity, or custom serializer changes. The replay tests cover concrete
values and behavior. No Magic rule or gameplay behavior changes.

Run `cargo test -p engine-core --test replay_ids` to compare
against `crates/engine-core/tests/data/replay-ids.txt`. Each
entry lists an ordinal and a variant. Parentheses give the number
of tuple fields. Braces list the serialized field names in order.
After adding a variant or a serialized enum, run
`cargo test -p engine-core --test replay_ids -- --ignored --exact append_new_ids`
and review the diff. The update checks all existing entries before
writing any additions. CI requires the manifest to match the declarations.

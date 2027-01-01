# D-1519. Bound stack use when translating nested zone effects

See [Forge effects](../forge/effects.md), CR 400, 401 and 701.23.

- Translation must be safe on the ordinary host stack, including a nested ability that the compiler ultimately rejects. Keeping temporaries for unrelated instructions in every recursive frame made debug builds sensitive to the size of the entire translator.
- Read zone changes, group zone changes, top-card selection and reveal-until as separate functions. Keep one shared parameter reader and target chain. An unsupported field, illegal follow-up or unresolved reference still blocks the entire script.
- This refactor must leave the compiled catalog, coverage blockers and deterministic game traces unchanged.

# D-555 — Destroy all objects from independent target words

Rules effective November 6, 2026. See
[paired moves](d168-paired-moves.md) and
[the target rules](d113-several-targets.md).

* CR 115.3. Each separate target word needs its own legal choice.
  An object may occupy several slots whose restrictions it satisfies.
* CR 608.2b–c, 701.8, 603.10a. Check each slot independently
  when resolution begins. The single destruction instruction
  proposes one move per distinct legal permanent, all together.
  In particular, saving a permanent through regeneration protects
  it from that instruction even if it filled more than one slot.

Forge AbilityUtils.getDefinedCards collects Targeted across all
target choices in the ability chain. A target-only Pump record
can name a slot for the final Destroy without changing the object.

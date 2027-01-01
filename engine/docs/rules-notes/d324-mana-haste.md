# D-324 — Exertion for mana and haste granted by the mana spent

See [exert](d284-exert.md) (CR 701.43a–c, 502.3),
[mana riders](d110-mana-riders.md) (CR 106.6–6a, 601.2g–i, 605.3)
and [effects across zones](d091-zones.md) (CR 400.7a).
Tested with [invented scripts](../../crates/harness/tests/forge_exert_mana.rs).

- Exerting the source of a mana ability is an activation cost. Pay it
  even if the mana goes unused, before any mana is made. Exertion is
  distinct from the tap cost. It can affect a land as well as a
  creature and expires with the next actual untap step of the player
  who paid. It doesn't prevent another way of untapping the source.
- The additional effect travels with **each** unit produced by this
  ability. Plain mana of the same type (including from a separate
  trigger) has no effect. The player chooses which units to spend.
  Judge the spell actually paid for at payment, including its face.
- CR 601.2i, 613.1f, 613.7b. After all costs, apply the grant to the
  spell before cast triggers. The effect keeps that timestamp when
  the spell becomes a permanent. Losing control does not remove it.
  A copy of the spell didn't spend the mana and doesn't get the
  granted ability (CR 707.2, 707.10).
- CR 702.10, 611.2a, 514.2. Haste permits attacking or using a tap
  ability immediately. Distinguish haste until end of turn from a
  grant with no stated duration. Neither survives a subsequent zone
  change of the permanent.

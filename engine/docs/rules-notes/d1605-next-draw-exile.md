# D-1605 Replace one player’s next draw with a playable exile

See [draw replacements](d650-draw-instead.md) and [CR 113.7a, 121.2,
121.6, 305.2, 400.7, 601.3, 611.2, 614.5–6 and 616.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
effective 2026-11-06.

- Lock in the affected opponent as the trigger resolves. The next
  eligible draw can occur during upkeep. Removing the source does not
  end the replacement. Unused replacements expire at cleanup.
- For competing replacements the drawing player chooses which to
  apply. Consume this effect only if it actually replaces the draw.
  An empty library means no exile and no failed draw. Multiple draws
  are processed individually and replacement actions use no stack.
- Play permission belongs to the drawing player for the actual exiled
  object only. It lasts through the turn, retains timing restrictions
  and costs, and does not grant an extra land play. Playing the card
  or moving it elsewhere does not restore the consumed replacement.

Tests in `crates/harness/tests/forge_next_draw_exile.rs`.

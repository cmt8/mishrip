# D-301 — Tokens attacking each opponent

See [CR 508.4–5, 506.3](d107-enters-attacking.md), [additional token
instructions](d224-token-instructions.md) and [attack assignment in a
batch](d228-myriad.md). Tests in
`crates/harness/tests/forge_attacking_each_opponent.rs`.

- CR 608.2f–h, 111.2. Count opponents still in the game when the
  ability resolves. The ability's controller creates one simultaneous
  batch of tokens, with a specified number for each opponent.
- CR 508.4, 506.3. Each eligible attacking token has a limited choice
  of defenders, either its assigned opponent or a planeswalker
  controlled by that opponent. These are choices, not targets.
  Entering the battlefield attacking doesn't trigger attack abilities.
- CR 614.1a, 701.7b. Replacing or multiplying the tokens preserves
  those instructions. Additional tokens proportional to the originals
  share their allocation. An extra token added once per batch can
  attack any opponent in that batch or their planeswalker.

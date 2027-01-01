# D-1606 Copy the enchanted permanent on the first token creation

See [first token creation](d1416-first-token-copy.md) and CR 111.2,
303.4, 614.5, 614.16, 616.1, 701.7 and 707.2.

- A permanent-enchanting Aura looks at the attached permanent when
  its controller would create tokens for the first time that turn.
  An Equipment with a creature-only condition still needs a creature.
- Offer one optional replacement for the whole creation, preserving
  instructions such as entering tapped. Read the host’s copiable values,
  excluding counters and bonuses. A later creation this turn cannot
  qualify even if the first replacement was declined.
- The host must still be attached on the battlefield. The Aura's
  enchant ability governs targeting and legal attachment.

Tests in `crates/harness/tests/forge_first_enchanted_tokens.rs` and
`crates/harness/tests/forge_first_token_copy.rs`.

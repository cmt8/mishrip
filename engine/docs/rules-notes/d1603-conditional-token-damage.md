# D-1603 Resolve conditional damage after creating tokens

See [token triggers](d854-token-reflexive.md),
[trigger conditions](603-triggered-abilities.md) and
[CR 101.4, 115.4, 603.4, 603.12, 608.2h and 701.21](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
effective 2026-11-06.

- Check the presence of another permanent of the stated color after
  actual token creation. A failure prevents the reflexive trigger,
  including its target choice. Check again as each trigger resolves.
  Count the creatures controlled at that point to determine damage.
- Count one trigger per successful original token or complete group.
  The source cannot satisfy “other” even if it has the stated color.
- For a choice among nonland permanents, opponents choose in APNAP
  order. One permanent can be kept under several types. Exclude lands
  from both the choices and the subsequent simultaneous sacrifice.

Tests in `crates/harness/tests/forge_conditional_token_damage.rs`.

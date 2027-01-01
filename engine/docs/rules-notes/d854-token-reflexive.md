# D-854 Trigger once for each original token or complete group created

See [CR 603.12–12a and 603.3d](d106-reflexive-and-lasting-triggers.md),
[CR 614.5–6 and 616.1](614-616-replacement-prevention.md),
[CR 111.2 and 603.2c](614-doublers-603.2d-additional-triggers.md)
and the one-token example in the
[Modern Horizons 3 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes).

- A reflexive trigger checks what happened during this resolution.
  The controller chooses whether to create tokens as the original
  optional ability resolves. Declining means no triggers. Merely
  making this choice is insufficient if creation is replaced.
- For “create a token. When you do,” a doubler makes two distinct
  occurrences. For “create two tokens. When you do,” four matching
  tokens give two triggers. This is a creation effect. The separate
  exception for a repeated cost does not apply.
- Count only new tokens of the requested template created by that
  player. Ignore old objects and unrelated additions or replacements.
  State-based actions happen after this check. Each target is chosen
  when its own reflexive trigger is put on the stack. A missing target
  cannot undo the token creation.
- Forge `TokenEffectBase` records only the matching prototypes for
  `RememberOriginalTokens`. Require the corresponding `TriggerAmount`
  with the exact divisor for the requested group, a cleanup and no
  additional object references.

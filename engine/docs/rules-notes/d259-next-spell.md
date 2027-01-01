# D-259 — Trigger on the next qualifying cast

[CR 603.2–3, 603.7a–e](603-triggered-abilities.md),
[resolution](608-resolution.md), [CR 514.2, 601.2i and 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Create the delayed triggered ability as its instruction resolves.
  The original spell or permanent is the source. The resolving
  instruction's controller controls the resulting ability, even if
  the source leaves or another player acquires it.
- “The next … this turn” means the first qualifying cast after
  creation, expiring at cleanup. Check the actual spell as it was
  cast. An earlier cast, a nonmatching spell and a copy put directly
  on the stack do not use it up. Mark each matching delayed ability
  consumed as it triggers, before any can resolve or be countered.
- Each trigger refers to that spell on the stack. The caster can
  respond before the trigger resolves. A nontargeting copy
  instruction still uses the spell as it last existed on the
  stack if it has left (608.2h). The existing copy instruction
  handles its choices and any permission to choose new targets.
- [Forge DelayedTrigger](../forge/effects.md) registers a single
  trigger and can restrict its lifetime to this turn. A static
  replacement or a condition about the first spell of the turn
  is outside this translation.

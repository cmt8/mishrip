# D-2623. A target opponent's permanents during their next untap

[CR 113.7a, 122.1d, 502.1–3, 611.2a,c, 614.10a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Kaldheim release notes](https://magic.wizards.com/en/news/feature/kaldheim-release-notes-2021-01-22).

- The ability targets an opponent. On resolution it imposes a rule
  for that player's next untap step. It does not tap any permanent.
  The rule persists when its source leaves.
- Check the active player's matching permanents after phasing and
  before any untaps. Include later arrivals, later control changes
  and permanents untapped when the ability resolved. An object no
  longer controlled by the affected player is outside the effect.
- A skipped step does not consume the restriction. At the specified
  step a prohibited untap never attempts to untap, so a stun counter
  remains. Consume the effect even if no permanent matches.
- D-2024 concerns permanent identities fixed by an earlier instruction.
  Keep that case separate, including its treatment of control changes.

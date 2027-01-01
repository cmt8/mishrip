# D-1256. Blight as a printed optional additional cost

[CR 118.8, 118.9d, 601.2b–h, 608.2b, 701.68, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06) and [D-1255](d1255-blight-cost.md).

- Announce whether to pay the optional cost before choosing targets.
  If no creature can take the counters the spell can still be cast without
  blighting. The choice of recipient waits until payment. There is no
  targeting restriction on the creature receiving those counters.
- A paid additional cost improves the effect even when counter placement
  is modified by a replacement. Target legality is checked again on
  resolution, so killing the only target by blighting it can still cause
  the whole spell to fail to resolve.
- A spell copy inherits the decision to pay without a second payment.
  As for [waterbend](d1224-optional-waterbend.md), link Forge's
  `Count$OptionalGenericCostPaid` to the printed cost on that spell.
- CR 700.2, 601.2b–c. If paying the additional cost makes a modal spell
  choose every mode, offer that branch only if every mode has legal
  targets. Declining still permits exactly the printed number of modes.
  This uses the same choice order as [entwine](d177-entwine.md).

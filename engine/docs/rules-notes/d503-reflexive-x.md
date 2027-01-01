# D-503 — Paying X and creating a reflexive trigger

[CR 107.1, 107.3f, 118.3–5, 118.12, 603.3, 603.12, 605.3a, 608.2g](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(November 6, 2026) and the
[Zendikar Rising Release Notes](https://magic.wizards.com/en/news/feature/zendikar-rising-release-notes-2020-09-10).

- A trigger with a resolution payment of X goes on the
  stack first, without the target of its reflexive trigger.
  Choose whether to pay during resolution. Choosing X equal
  to zero is distinct from declining payment.
- Determine the amount payable at that moment using the
  normal payment planner. Mana abilities can be activated
  during payment. A price in a specified color reserves
  actual mana for that color, subject to spending permissions
  and restrictions.
- Once the cost is paid, create a reflexive trigger with the
  paid amount. Put it on the stack after resolution, choose
  any targets then and allow responses. Its effect refers
  to the paid amount even if the source has departed.

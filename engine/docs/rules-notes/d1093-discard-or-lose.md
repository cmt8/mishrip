# D-1093 — Each opponent loses life unless they discard a specified number

[CR 101.4, 118.3, 118.11–12a, 402.3, 608.2c–h, 701.9, 726](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [D-467](d467-repeated-payments.md).

- If both numbers depend on the monarch, evaluate that condition
  once as this instruction resolves. The chosen numbers apply
  to all opponents. They can differ from what they would have
  been when this ability first triggered.
- In APNAP order, each opponent may pay the entire discard cost.
  An opponent with too few cards cannot pay. Later choosers see
  the earlier decisions but no card identities from another hand.
- Apply all chosen discards together. A discard replaced by a
  different event still counts as payment. Then apply the loss
  to all nonpayers together. Do not check state-based actions or
  put triggers onto the stack between the two events.

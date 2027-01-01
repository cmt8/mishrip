# D-288 — Mana spent to cast a spell

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
106.1, 400.7, 601.2b, 601.2f–h, 608.2h, 707.10,
[casting](601-casting-602-activating-605-mana.md),
[spending restrictions](d110-mana-riders.md) and
[X on entry](d161-spell-x-in-enters.md).

> 400.7d An ability of a permanent can reference information about the spell that became that permanent as it resolved, […]

- Converge counts distinct colors of actual mana spent to cast the
  spell. Colorless mana is a type of mana and has no color. A payment
  of three blue mana counts as one color. A player can spend colored
  mana for generic costs, including additional costs and commander tax.
- Use the payment made after cost reductions, convoke, improvise, delve,
  and hybrid and Phyrexian announcements. Spending restricted mana
  counts. Paying to activate a mana ability is a separate payment. A
  free spell with no other mana payment contributes zero colors.
- A spell copy is not cast. It has announced choices such as X but
  no mana was spent to cast that copy. A card cast face down still has
  a public payment. The colors of mana spent reveal no card identity.
- The permanent entering from the stack can use this information in
  replacements and triggers. A triggered ability that outlives its
  source retains it through last known information. Phasing preserves
  the same object. Later zone changes clear the record (CR 400.7).
  A copied permanent uses its own payment, as payment history is not
  copiable (CR 707.2).

Invented games in [forge_converge.rs](../../crates/harness/tests/forge_converge.rs).

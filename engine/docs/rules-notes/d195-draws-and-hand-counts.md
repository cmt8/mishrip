# D-195 — The first draw of a draw step and counting another hand

Rules effective November 6, 2026. See [CR 504.1–2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[drawing](d113-each-player-draws.md), [triggers](603-triggered-abilities.md),
[resolving](608-resolution.md), [costs](601-casting-602-activating-605-mana.md),
[Forge Drawn](../forge/triggers-statics-replacements-keywords.md), and
[Forge Mana and GainLife](../forge/effects.md) §§8–9.
Invented games in `crates/harness/tests/forge_draw_step_cards.rs`.

> 504.1. First, the active player draws a card. This turn-based action doesn’t use the stack.

- CR 121.2, 504.1, 603.2c, 614.6. Count only cards actually drawn,
  one at a time. The first draw during the player's own draw step
  can occur later than the turn-based action if that draw is replaced.
  An upkeep draw, a draw in another player's draw step and a card
  simply put into the hand cannot be that first draw. Track the count
  independently of which abilities are present.
- CR 601.2b–c, 608.2b,h. A spell can target an opponent to count that
  opponent's cards and give mana or life to its controller. Declare
  the target at the normal time. Recheck it as resolution begins,
  then count the hand when the instruction uses that information.
  A condition permitting extra modes is tested when choosing modes.
- CR 601.2f, 602.2b. A reduction depending on the number of qualifying
  permanents uses the count when determining the activation cost.
  An inline count in Forge can specify the same expression as an SVar.
- CR 121.2, 101.4, 608.2h. On a joint draw by the controller
  and the player dealt combat damage, capture the actual damage
  in the trigger. Apply the shared count to each of those players
  still in the game, in APNAP order as for D-113.

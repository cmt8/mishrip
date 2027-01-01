# "If you created a token this turn"; "activate only if …" by a count (D-113 part 4)

Comprehensive Rules effective 2026-11-06 (`docs/rules/MagicCompRules.txt`), quoted. Tests:
`crates/harness/tests/forge_created_tokens.rs`.

> **111.1.** Some effects put tokens onto the battlefield. A token is a marker used to
> represent any permanent that isn’t represented by a card.

> **111.2.** The player who creates a token is its owner. The token enters the battlefield
> under that player’s control.

> **111.13.** A copy of a permanent spell becomes a token as it resolves. The token has the
> characteristics of the spell that became that token. The token is not “created” for the
> purposes of any replacement effects or triggered abilities that refer to creating a token.

> **608.3f** If the object that’s resolving is a copy of a permanent spell, it will become a
> token permanent as it is put onto the battlefield in any of the steps above. A token put onto
> the battlefield this way is no longer a copy of a spell and is not “created” for the purposes
> of any rules or effects that refer to creating a token.

> **602.5b** If an activated ability has a restriction on its use (for example, “Activate only
> once each turn”), the restriction continues to apply to that object even if its controller
> changes.

> **602.5.** A player can’t begin to activate an ability that’s prohibited from being
> activated. …

Reading:
- "You created a token this turn": a token an effect created this turn whose owner is you
  (111.2: its creator owns it) — still counted after it has left the battlefield (the turn's
  record of what entered, D-100). A copy of a permanent spell that became a token as it
  resolved was not created (608.3f), and neither was an opponent's.
- "Activate only if [something counted] …": a restriction on activating the ability (602.5),
  judged as the player would begin to activate it; once activated, nothing about it is asked
  again.

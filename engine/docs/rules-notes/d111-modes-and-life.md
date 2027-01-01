# How many modes, as it is cast; "your life total can't change"; "mana cost {0}" (D-111 part 2)

Comprehensive Rules effective 2026-11-06 (`docs/rules/MagicCompRules.txt`), quoted. Tests:
`crates/harness/tests/forge_mode_count.rs`, `forge_life_rules.rs`, `forge_mana_cost_filter.rs`.

## The number of modes is announced as the spell is cast

> **700.2.** A spell or ability is modal if it has two or more options in a bulleted list
> preceded by instructions for a player to choose a number of those options, such as “Choose
> one —.” Each of those options is a mode. …

> **700.2a** The controller of a modal spell or activated ability chooses the mode(s) as part
> of casting that spell or activating that ability. If one of the modes would be illegal (due
> to an inability to choose legal targets, for example), that mode can’t be chosen. (See rule
> 601.2b.)

> **700.2b** The controller of a modal triggered ability chooses the mode(s) as part of
> putting that ability on the stack. …

> **700.2g** A copy of a modal spell or ability copies the mode(s) chosen for it. The
> controller of the copy can’t choose a different mode. (See rule 707.10.)

> **601.2b** If the spell is modal, the player announces the mode choice (see rule 700.2). …

> **903.3d** If an effect refers to controlling a commander, it refers to a permanent on the
> battlefield that is a commander. …

Reading: "Choose one. If you control a commander as you cast this spell, you may choose both
instead" — how many modes may be chosen is decided when they are announced (601.2b), by the
condition as it is then; what happens to the condition later changes nothing (the modes are
chosen, and a copy has them, 700.2g). For a triggered ability, "as you cast" has no meaning;
the condition would be judged as it is put on the stack (700.2b).

## "Your life total can't change", "can't gain life", "can't lose life"

> **119.2.** Damage dealt to a player normally causes that player to lose that much life. See
> rule 120.3.

> **119.3.** If an effect causes a player to gain life or lose life, that player’s life total
> is adjusted accordingly.

> **119.4.** If a cost or effect allows a player to pay an amount of life greater than 0, the
> player may do so only if their life total is greater than or equal to the amount of the
> payment. If a player pays life, the payment is subtracted from their life total; in other
> words, the player loses that much life.

> **119.4b** Players can always pay 0 life, no matter what their (or their team’s) life total
> is, and even if an effect says players can’t pay life.

> **119.5.** If an effect sets a player’s life total to a specific number, the player gains or
> loses the necessary amount of life to end up with the new total.

> **119.7.** If an effect says that a player can’t gain life, that player can’t make an
> exchange such that the player’s life total would become higher; in that case, the exchange
> won’t happen. Similarly, if an effect redistributes life totals, a player can’t receive a new
> life total such that the player’s life total would become higher. In addition, a cost that
> involves having that player gain life can’t be paid, and a replacement effect that would
> replace a life gain event affecting that player won’t do anything.

> **119.8.** If an effect says that a player can’t lose life, that player can’t make an
> exchange such that the player’s life total would become lower; in that case, the exchange
> won’t happen. Similarly, if an effect redistributes life totals, a player can’t receive a new
> life total such that the player’s life total would become lower. In addition, a cost that
> involves having that player pay life can’t be paid.

> **119.9.** … If a player gains 0 life, no life gain event has occurred, and these abilities
> won’t trigger.

> **120.3a** Damage dealt to a player by a source without infect causes that player to lose
> that much life.

> **120.3f** Damage dealt by a source with lifelink causes that source’s controller to gain
> that much life, in addition to the damage’s other results.

Reading:
- "Can't gain life": no life gain event happens for that player — an effect's, lifelink's
  (120.3f), or the gaining half of setting a life total (119.5) — so nothing that triggers on
  life gained triggers (119.9), and an effect that would replace the gain ("if you would gain
  life, … instead") does nothing (119.7).
- "Can't lose life": no life loss happens — an effect's, damage's (120.3a: the damage is still
  dealt — it is still damage, lifelink's gain and damage triggers still happen; only the loss
  doesn't), paying life (119.4 *is* losing life) — and a cost that involves paying more than 0
  life can't be paid (119.8, 119.4b).
- "Your life total can't change" is both (the CR has no rule of its own for it; a life total
  changes only by gaining or losing life, 119.3, 119.5).

## "Mana cost {0} or {1}"

> **202.1.** A card’s mana cost is indicated by mana symbols near the top of the card. (See
> rule 107.4.) …

> **202.1b** Some objects have no mana cost. This normally includes all land cards, any other
> cards that have no mana symbols where their mana cost would appear, tokens (unless the
> effect that creates them specifies otherwise), and nontraditional Magic cards. Having no
> mana cost represents an unpayable cost (see rule 118.6). …

> **107.3.** Many objects use the letter X as a placeholder for a number that needs to be
> determined. Some objects have abilities that define the value of X; the rest let their
> controller choose the value of X.

Reading: "an artifact card with mana cost {0} or {1}" asks for the mana cost as printed — a
card with no mana cost has none (not {0}), and one whose cost has {X} has not {0} or {1}.

# Counters with rules of their own: keyword, shield, stun, finality (D-101)

Comprehensive Rules effective 2026-11-06 (`docs/rules/MagicCompRules.txt`), quoted.

## The counters

> **122.1b** A keyword counter on a permanent or on a card in a zone other than the
> battlefield causes that object to gain that keyword. The keywords that a keyword counter
> can be are flying, first strike, double strike, deathtouch, decayed, exalted, haste,
> hexproof, indestructible, lifelink, menace, reach, shadow, trample, and vigilance, as well
> as any variants of those keywords. See rule 613.1f.
>
> **122.1c** One or more shield counters on a permanent create a single replacement effect
> and a single prevention effect that protect the permanent. These effects are “If this
> permanent would be destroyed as the result of an effect, instead remove a shield counter
> from it” and “If damage would be dealt to this permanent, prevent that damage and remove a
> shield counter from it.” See rule 614, “Replacement Effects,” and rule 615, “Prevention
> Effects.”
>
> **122.1d** One or more stun counters on a permanent create a single replacement effect
> that stops the permanent from untapping. That effect is “If a permanent with a stun
> counter on it would become untapped, instead remove a stun counter from it.”
>
> **122.1h** One or more finality counters on a permanent create a single replacement effect
> that stops the permanent from going to the graveyard. That effect is “If this permanent
> would be put into a graveyard from the battlefield, exile it instead.”
>
> **122.2.** Counters on an object are not retained if that object moves from one zone to
> another. …

(122.1e loyalty, 122.1f poison, 122.1g defense, 122.1i rad, 122.1j hone: other tasks.)

## Keyword counters in the layers

> **613.1f** Layer 6: Ability-adding effects, keyword counters, ability-removing effects, and
> effects that say an object can’t have an ability are applied.
>
> **613.7c** Each counter receives a timestamp as it’s put on an object or player. If that
> object or player already has a counter of that kind on it, each counter of that kind
> receives a new timestamp identical to that of the new counter.
>
> **613.7d** An object receives a timestamp at the time it enters a zone.

So a keyword counter is a layer-6 effect with the counter's timestamp: an ability-removing
effect ("loses all abilities") with an earlier timestamp doesn't remove the keyword a later
counter gives; one with a later timestamp does. Counters a permanent enters with get their
timestamp as it enters (613.7c with 613.7d: at the same time).

## Replacement and prevention

> **614.1a** Effects that use the word “instead” are replacement effects.
>
> **614.6.** If an event is replaced, it never happens. A modified event occurs instead,
> which may in turn trigger abilities.
>
> **615.1a** Effects that use the word “prevent” are prevention effects.
>
> **615.12.** Some effects state that damage “can’t be prevented.” If unpreventable damage
> would be dealt, any applicable prevention effects are still applied to it. Those effects
> won’t prevent any damage, but any additional effects they have will take place.
>
> **616.1e** Any of the applicable replacement and/or prevention effects may be chosen.
> (616.1: the affected object's controller chooses.)
>
> **614.17c** If an event can’t happen, it can only be replaced by a self-replacement
> effect. Other replacement and/or prevention effects can’t modify or replace it.
>
> **702.12b** A permanent with indestructible can’t be destroyed.

> **701.8b** The only ways a permanent can be destroyed are as a result of an effect that
> uses the word “destroy” or as a result of the state-based actions that check for lethal
> damage (see rule 704.5g) or damage from a source with deathtouch (see rule 704.5h).
>
> **701.19a** … “Regenerate [permanent]” means “The next time [permanent] would be
> destroyed this turn, instead remove all damage marked on it and its controller taps it.”

What follows: a shield counter's destruction replacement applies only to destruction "as
the result of an effect" — a "destroy" instruction, not the state-based destruction of
704.5g/h (which a regeneration shield does replace, 701.8b–c). Its damage prevention
applies to any damage, and so keeps lethal and deathtouch damage from being dealt at all.
It does nothing to sacrifice, exile, or toughness 0 (704.5f: put into the graveyard, not
destroyed). With a regeneration shield also applicable, the controller chooses (616.1e).
An indestructible permanent's destruction can't happen, so no shield counter is used
(614.17c). For [unpreventable damage](d918-unpreventable-damage.md), remove the counter
and deal the damage (615.12).

## Untapping

> **701.26b** To untap a permanent, rotate it back to the upright position from a sideways
> position. Only tapped permanents can be untapped.
>
> **502.3.** Third, the active player determines which permanents they control will untap.
> Then they untap them all simultaneously. … effects can keep one or more of a player’s
> permanents from untapping.
>
> **107.6.** The untap symbol is {Q}. … A permanent that’s already untapped can’t be
> untapped again to pay the cost.

So a stun counter on an untapped permanent stays (it would not "become untapped"); the next
time the permanent would untap — in the untap step or by an effect — one stun counter is
removed instead. {Q} costs are not built in this engine, so the question of a replaced
untap as a cost does not arise yet (no rule in this edition says it outright).

## Proliferate

> **701.34a** To proliferate means to choose any number of permanents and/or players that
> have a counter, then give each one additional counter of each kind that permanent or
> player already has.

## Tests (crates/harness/tests/forge_rule_counters.rs)

| Test | Rule |
|---|---|
| `cr_122_1b_a_flying_counter_gives_flying` | 122.1b, 613.1f |
| `cr_613_7c_a_keyword_counter_and_losing_all_abilities` | 613.1f, 613.3, 613.7c |
| `cr_122_1c_a_shield_counter` | 122.1c, 701.8b, 704.5f |
| `cr_122_1c_shield_against_deathtouch_and_two_blockers` | 122.1c, 704.5h |
| `cr_616_1_shield_counter_or_regeneration` | 616.1e, 614.17c, 702.12b |
| `cr_122_1d_stun_counters` | 122.1d, 502.3, 701.26b |
| `cr_122_1h_a_finality_counter` | 122.1h |
| `cr_701_34a_proliferate_over_rule_counters` | 701.34a, 613.7c |
| `cr_704_5h_deathtouch_with_infect` | 704.5h, 120.3d |
| `compiled_and_blocked_shapes` | (invariant 15) |

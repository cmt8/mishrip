# D-105 part 1 — a filter on the counters an object has

- **Source:** Comprehensive Rules effective **November 6, 2026** (local `docs/rules/MagicCompRules.txt`, not committed).
- **Used by:** `Selector::counters: Vec<CounterTest>` (Forge `counters_<cmp><n>_<KIND>`), matched in `layers::matches_parts` from `Characteristics::counters`.

## Verbatim text

> 122.1. A counter is a marker placed on an object or player that modifies its characteristics and/or interacts with a rule, ability, or effect. Counters are not objects and have no characteristics. Notably, a counter is not a token, and a token is not a counter. Counters with the same name or description are interchangeable.
>
> 122.1a A +X/+Y counter on a creature or on a creature card in a zone other than the battlefield, where X and Y are numbers, adds X to that object’s power and Y to that object’s toughness. Similarly, -X/-Y counters subtract from power and toughness. See rule 613.4c.
>
> 122.2. Counters on an object are not retained if that object moves from one zone to another. The counters are not “removed”; they simply cease to exist. See rule 400.7.
>
> 122.3. If a permanent has both a +1/+1 counter and a -1/-1 counter on it, N +1/+1 and N -1/-1 counters are removed from it as a state-based action, where N is the smaller of the number of +1/+1 and -1/-1 counters on it. See rule 704.
>

## What the engine takes from it

- **A counter is not a characteristic (122.1)**: it "modifies its characteristics and/or interacts with a rule". A selector can still ask how many counters of a kind an object has ("creatures with a +1/+1 counter on them"). The engine holds them in `GameObject::counters` and copies them into the object's `Characteristics::counters` when the layered view is made, so every place that matches a selector against characteristics (targets, counts, trigger filters, statics) sees them without a new `Facts` field, and a gone permanent's last known characteristics (`Lki::chars`) carry the counters it last had (608.2h).
- **Inside the layer walk**: no layer adds or removes counters (a keyword counter's *keyword* is a layer-6 effect, 122.1b, but the number of counters does not change), so the walk's starting view already holds them (`compute_walk`); a static "creatures with a +1/+1 counter on them have trample" gets its set from them in the walk, and the dependency shortcuts (`could_matter`, `depends`, the prefilter) need nothing: no effect of the walk can change the answer to "how many counters". The layer audit run confirms it.
- **Off the battlefield (122.2)** an object has no counters: a card in a graveyard has none.
- **+1/+1 and -1/-1 (122.3)** annihilate as a state-based action, so "with a +1/+1 counter" and "with a -1/-1 counter" are never both true after the check.

## Forge's reading (for the compiler)

`CardProperty`: `counters_<cmp><n>_<TYPE>` compares `card.getCounters(type)` with `n` using `Expressions.compare` (`GE`, `LE`, `EQ`, `LT`, `GT`, `NE`); `n` is evaluated with `AbilityUtils.calculateAmount`, so it may be a variable. Built: a literal `n` with `GE LE EQ LT GT`. Left blocked by name: a variable `n` (`filter:.counters_GEX_PNPN`), `NE` (`filter:.counters_NE<n> (this comparison)`), and the `…ReceivedThisTurn` variant (a different record). `HasCounters` (any kind) is another property, not built here.

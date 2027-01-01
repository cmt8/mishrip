//! D-1738. Apply minimum total spell costs last, before payment.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars,
    mana::ManaType::Colorless, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GATE: &str = "Name:Test River Toll\nManaCost:2\nTypes:Artifact\n\
S:Mode$ SetCost | Type$ Spell | ValidCard$ Card | IsPresent$ Card.Self+untapped | RaiseTo$ True | Amount$ 3 | Description$ Text.\n\
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const TITLE: &str = "Test River Toll";
const NAME: &str = "Test Summer Watcher";
const LOWER: &str = "Name:Test Low Gate\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ SetCost | Type$ Spell | ValidCard$ Card | IsPresent$ Card.Self+untapped | RaiseTo$ True | Amount$ 2 | Description$ Text.\nOracle:Text.";
const TAX: &str = "Name:Test Border Sign\nManaCost:2\nTypes:Artifact\n\
S:Mode$ RaiseCost | Activator$ Opponent | Type$ Spell | Amount$ 1 | Description$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Spellbook\nManaCost:2\nTypes:Artifact\n\
S:Mode$ ReduceCost | ValidCard$ Creature | Type$ Spell | Activator$ You | Amount$ 2 | Description$ Text.\nOracle:Text.";
const COLOR: &str = "Name:Test Beacon\nManaCost:2\nTypes:Artifact\n\
S:Mode$ ReduceCost | ValidCard$ Elf | Type$ Spell | Activator$ You | Amount$ 1 | Color$ W U | IgnoreGeneric$ True | Description$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Moss Rock\nManaCost:3\nTypes:Artifact\n\
A:AB$ GainLife | Cost$ 1 | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Market Day\nManaCost:0\nTypes:Instant\n\
A:SP$ Draw | NumCards$ 1 | SubAbility$ Use | SpellDescription$ Text.\n\
SVar:Use:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";
fn scene(cost: &str, extra: &str, forests: usize) -> Scenario {
    let spell =
        format!("Name:{NAME}\nManaCost:{cost}\nTypes:Creature Elf\nPT:1/1\n{extra}\nOracle:Text.");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GATE, LOWER, TAX, CUT, COLOR, ROCK, FREE, &spell], &[]),
        1738,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    for _ in 0..forests {
        sc.card(A, Battlefield, "Forest");
    }
    sc
}
fn spent(s: &Script) -> u32 {
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.st.object(s.st.stack.last().unwrap().id)
        .spent_to_cast
        .total()
}
#[test]
fn apply_largest_untapped_minimum_after_increases_and_reductions() {
    for (cost, needed) in [("0", 3), ("2 G", 3), ("5 G", 5)] {
        for short in [true, false] {
            let mut sc = scene(cost, "", needed - usize::from(short));
            sc.cards(B, Battlefield, &[TITLE, "Test Border Sign", TITLE]);
            sc.cards(A, Battlefield, &["Test Low Gate", "Test Spellbook"]);
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(s.find(B, Battlefield, TITLE).unwrap())).join(" ");
            assert!(
                text.contains("untapped") && text.contains("less than three mana"),
                "{text}"
            );
            assert_eq!(s.can_cast(NAME), !short);
            if !short {
                s.cast(NAME).pay();
                assert_eq!(spent(&s), needed as u32);
            }
        }
    }
}
#[test]
fn tap_for_mana_after_lock_preserves_this_price_only_and_replays() {
    let mut sc = scene("0", "", 2);
    let gate = sc.card(A, Battlefield, TITLE);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).tap(TITLE, Colorless);
    assert!(s.st.object(gate).tapped);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pay();
        assert_eq!(spent(g), 3);
        assert_eq!(chars(&g.st, g.st.stack[0].id).mana_value(), 0);
        g.pass_all().cast(NAME);
        assert_eq!(spent(g), 0);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn activations_keep_their_own_prices() {
    let mut sc = scene("0", "", 1);
    sc.card(B, Battlefield, TITLE);
    sc.card(A, Battlefield, "Test Moss Rock");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast(NAME));
    s.activate("Test Moss Rock").pay().pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn waived_mana_cost_still_needs_the_minimum() {
    for enough in [false, true] {
        let mut sc = scene("U", "", if enough { 6 } else { 5 });
        sc.card(B, Battlefield, TITLE);
        sc.card(A, Hand, "Test Market Day");
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast(NAME));
        s.cast("Test Market Day").pay().pass_all();
        assert_eq!(s.has(|_, o| matches!(o, OptionDesc::Card { .. })), enough);
        if enough {
            s.pick("cast", |_, o| matches!(o, OptionDesc::Card { .. }))
                .pay();
            assert_eq!(spent(&s), 3);
        }
    }
}
#[test]
fn hybrid_equivalents_and_colored_reductions_precede_the_floor() {
    for n in [2, 3] {
        let mut sc = scene("WU WU", "", n);
        sc.card(B, Battlefield, TITLE);
        sc.card(A, Battlefield, "Test Beacon");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), n == 3);
        if n == 3 {
            s.cast(NAME).pay();
            assert_eq!(
                s.count(
                    |e| matches!(e,Event::HybridChosen{choices,..}if choices[0].amounts==[1,1])
                ),
                1
            );
            assert_eq!(spent(&s), 3);
        }
    }
}
#[test]
fn phyrexian_life_never_counts_toward_the_mana_minimum() {
    for life in [0, 2] {
        let mut sc = scene("2 UP", "", 3);
        sc.card(B, Battlefield, TITLE);
        sc.card(A, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pick(
                "choose mana or life",
                |_, o| matches!(o,OptionDesc::PhyrexianMana{choice} if choice.life==life),
            )
            .pay();
        assert_eq!(s.st.player(A).life, 40 - life as i32);
        assert_eq!(spent(&s), 3);
    }
}
#[test]
fn offering_does_not_apply_again_after_the_minimum() {
    for enough in [false, true] {
        let mut sc = scene("4", "K:Offering:Artifact", if enough { 3 } else { 2 });
        sc.card(B, Battlefield, TITLE);
        let rock = sc.card(A, Battlefield, "Test Moss Rock");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), enough);
        if enough {
            s.cast(NAME)
                .pick("offering", |_, o| *o == OptionDesc::Card { card: rock })
                .pay();
            assert_eq!(spent(&s), 3);
            assert!(s.find(A, Graveyard, "Test Moss Rock").is_some());
        }
    }
}
#[test]
fn paying_generic_units_by_delve_or_improvise_can_cover_the_whole_floor() {
    for delve in [false, true] {
        let mut sc = scene("0", if delve { "K:Delve" } else { "K:Improvise" }, 0);
        sc.card(B, Battlefield, TITLE);
        if delve {
            sc.cards(A, Graveyard, &["Island"; 3]);
        } else {
            sc.cards(A, Battlefield, &["Test Moss Rock"; 3]);
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay();
        if delve {
            assert_eq!(s.kind(), ChoiceKind::Delve);
            s.respond(Response::Pick(vec![0, 1, 2]));
            assert_eq!(s.st.zones.list(Exile, A).len(), 3);
        } else {
            assert_eq!(
                s.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| s.st.object(id).tapped)
                    .count(),
                3
            );
        }
        assert_eq!(spent(&s), 0);
    }
}
#[test]
fn reject_other_effects_zones_and_restrictions() {
    for bad in [
        GATE.replace("RaiseTo$ True", "RaiseTo$ False"),
        GATE.replace("Type$ Spell", "Type$ Ability"),
        GATE.replace("Card.Self+untapped", "Card.Self+tapped"),
        GATE.replace("Amount$ 3", "Amount$ 0"),
        GATE.replace("Amount$ 3", "Amount$ 3 | Activator$ Opponent"),
        GATE.replace("ValidCard$ Card", "ValidCard$ Creature"),
        GATE.replace("ValidCard$ Card", "ValidCard$ Card | EffectZone$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// The floor is a payment rule. It changes neither X nor the amounts
// that later instructions read from X.
#[test]
fn the_amount_chosen_for_x_precedes_the_floor() {
    for x in [0, 1, 2, 3, 4] {
        let mut sc = scene("X", "K:etbCounter:P1P1:X\nSVar:X:Count$xPaid", 4);
        sc.card(B, Battlefield, TITLE);
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(x).pay();
        assert_eq!(spent(&s), x.max(3));
        assert_eq!(chars(&s.st, s.st.stack[0].id).mana_value(), x);
        s.pass_all();
        let id = s.find(A, Battlefield, NAME).unwrap();
        assert_eq!(
            s.st.object(id)
                .counters_of(card_model::CounterKind::PlusOne),
            x
        );
    }
}

#[test]
fn tapping_the_source_before_starting_a_cast_does_change_the_price() {
    let mut sc = scene("1", "", 0);
    sc.card(A, Battlefield, TITLE);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast(NAME));
    s.tap(TITLE, Colorless);
    assert!(s.can_cast(NAME));
    s.cast(NAME).pay();
    assert_eq!(spent(&s), 1);
}

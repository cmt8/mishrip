//! D-2709. A historic threshold is an activation cost.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    mana::ManaType::Green, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Copper Sage";
const SAGE: &str = "Name:Test Copper Sage\nManaCost:5\nTypes:Legendary Creature Wizard\nPT:1/3\n\
 S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ X | EffectZone$ All | Description$ Text.\n\
 A:AB$ Effect | Cost$ ExileFromGrave<1+/Card.Historic+withTotalCMCGE5> | Name$ Emblem — Test Copper Sage | Duration$ Permanent | Stackable$ False | StaticAbilities$ Set | SpellDescription$ Text.\n\
 SVar:Set:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ Battlefield | SetPower$ 5 | SetToughness$ 4 | Description$ Text.\n\
 SVar:X:Count$ValidGraveyard Card.Historic+YouOwn\nOracle:Text.";
const COIN: &str = "Name:Test Copper Coin\nManaCost:2\nTypes:Legendary Artifact\nOracle:";
const BELL: &str = "Name:Test Copper Bell\nManaCost:X X\nTypes:Artifact\nOracle:";
const BEAR: &str = "Name:Test Copper Bear\nManaCost:7\nTypes:Creature Bear\nPT:3/2\nOracle:";
const BIRD: &str = "Name:Test Copper Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:";
const TALE: &str = "Name:Test Copper Tale\nManaCost:3\nTypes:Enchantment Saga\nK:Chapter:2:Read,Read\nSVar:Read:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MANA: &str = "Name:Test Copper Tomb\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T ExileFromGrave<1/Card> | Produced$ Any | SpellDescription$ Text.\nOracle:Text.";
const PERMIT: &str = "Name:Test Copper Gate\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Creature.YouOwn | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Copper Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BASE: &str = "Name:Test Copper Hall\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | SetPower$ 2 | SetToughness$ 3 | Description$ Text.\nOracle:Text.";

fn scene(sage: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[sage, COIN, BELL, BEAR, BIRD, TALE, MANA, PERMIT, KILL, BASE],
            &[],
        ),
        2709,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc
}
fn choose(s: &mut Script, id: ObjectId) {
    s.pick("graveyard card", |_, o| *o == OptionDesc::Card { card: id });
}
fn can_activate(s: &Script, sage: ObjectId) -> bool {
    s.options()
        .iter()
        .any(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==sage))
}
fn stats(s: &Script, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let c = chars(&s.st, id);
    (c.power, c.toughness)
}

#[test]
fn a_spell_leaves_the_graveyard_before_the_discount_and_locks_its_price_before_mana() {
    for zone in [Hand, Graveyard] {
        for enough in [false, true] {
            let mut sc = scene(SAGE);
            sc.card(A, zone, NAME);
            sc.card(A, Battlefield, "Test Copper Gate");
            sc.card(A, Battlefield, "Test Copper Tomb");
            if enough {
                sc.card(A, Battlefield, "Island");
            }
            // Three historic cards. Neither the second property of the coin,
            // the nonhistoric bear nor the opposing card counts.
            let coin = sc.card(A, Graveyard, "Test Copper Coin");
            sc.cards(
                A,
                Graveyard,
                &["Test Copper Tale", "Test Copper Bell", "Test Copper Bear"],
            );
            sc.card(B, Graveyard, NAME);
            let mut s = Script::new(sc.build());
            assert_eq!(s.can_cast(NAME), enough);
            if enough {
                s.cast(NAME).tap("Test Copper Tomb", Green);
                choose(&mut s, coin);
                s.pay();
                assert_eq!(s.st.stack.len(), 1);
                assert_eq!(chars(&s.st, s.st.stack[0].id).mana_value(), 5);
                s.pass_all();
                assert!(s.find(A, Battlefield, NAME).is_some());
            }
        }
    }
}

#[test]
fn only_own_historic_cards_contribute_and_mana_x_is_zero() {
    let mut sc = scene(SAGE);
    let sage = sc.card(A, Battlefield, NAME);
    sc.cards(
        A,
        Graveyard,
        &[
            "Test Copper Coin",
            "Test Copper Coin",
            "Test Copper Bell",
            "Test Copper Bear",
        ],
    );
    sc.card(B, Graveyard, "Test Copper Tale");
    let s = Script::new(sc.build());
    assert!(!can_activate(&s, sage));
    let text = rules_text(s.st.card_def(sage)).join(" ");
    assert!(
        text.contains("historic cards")
            && text.contains("mana value 5 or greater")
            && text.contains("emblem"),
        "{text}"
    );
}

#[test]
fn pay_together_before_responses_allow_extra_cards_and_apply_the_emblem_after_the_source_dies() {
    for extra in [false, true] {
        let mut sc = scene(SAGE);
        let sage = sc.card(A, Battlefield, NAME);
        let bear = sc.card(A, Battlefield, "Test Copper Bear");
        sc.counters(bear, CounterKind::PlusOne, 1);
        let theirs = sc.card(B, Battlefield, "Test Copper Bear");
        let [coin, story, bell] = ["Test Copper Coin", "Test Copper Tale", "Test Copper Bell"]
            .map(|name| sc.card(A, Graveyard, name));
        sc.card(A, Graveyard, "Test Copper Bear");
        sc.card(B, Graveyard, NAME);
        sc.cards(A, Hand, &["Test Copper Break", "Test Copper Bird"]);
        let mut s = Script::new(sc.build());
        s.activate(NAME);
        assert_eq!(s.kind(), ChoiceKind::ExileHistoric { remaining: 5 });
        assert_eq!(s.options().len(), 3);
        choose(&mut s, coin);
        assert_eq!(s.kind(), ChoiceKind::ExileHistoric { remaining: 3 });
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            choose(g, story);
            assert_eq!(g.kind(), ChoiceKind::ExileHistoric { remaining: 0 });
            assert_eq!(g.options(), [OptionDesc::Card { card: bell }]);
            assert_eq!(g.decision().prim, Primitive::PickN { min: 0, max: 1 });
            assert!(g.st.zones.exile.is_empty());
            g.respond(Response::Pick(if extra { vec![0] } else { vec![] }));
            assert_eq!(g.st.zones.exile.len(), 2 + usize::from(extra));
            assert_eq!(g.st.stack.len(), 1);
            g.cast("Test Copper Break").target_object(sage).pass_all();
            assert_eq!(stats(g, bear), (Some(4), Some(3)));
            g.pass_all();
            assert_eq!(stats(g, bear), (Some(6), Some(5)));
            assert_eq!(stats(g, theirs), (Some(3), Some(2)));
            g.cast("Test Copper Bird").pass_all();
            let bird = g.find(A, Battlefield, "Test Copper Bird").unwrap();
            assert_eq!(stats(g, bird), (Some(5), Some(4)));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn separate_emblems_apply_in_timestamp_order_with_a_later_setter_between_them() {
    let mut sc = scene(SAGE);
    let sage = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Copper Hall");
    let exiles = [NAME, NAME].map(|n| sc.card(A, Graveyard, n));
    let mut s = Script::new(sc.build());
    s.activate(NAME);
    choose(&mut s, exiles[0]);
    s.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(stats(&s, sage), (Some(5), Some(4)));
    s.cast("Test Copper Hall").pass_all();
    assert_eq!(stats(&s, sage), (Some(2), Some(3)));
    s.activate(NAME);
    choose(&mut s, exiles[1]);
    s.pass_all();
    assert_eq!(stats(&s, sage), (Some(5), Some(4)));
    assert_eq!(s.st.zones.command.len(), 2);
}

#[test]
fn nested_mana_payment_must_leave_enough_historic_cards() {
    let costed = SAGE.replace("Cost$ ExileFromGrave", "Cost$ G ExileFromGrave");
    for extra in [false, true] {
        let mut sc = scene(&costed);
        let sage = sc.card(A, Battlefield, NAME);
        sc.card(A, Battlefield, "Test Copper Tomb");
        sc.cards(A, Graveyard, &["Test Copper Coin", "Test Copper Tale"]);
        let spare = extra.then(|| sc.card(A, Graveyard, "Test Copper Bear"));
        let mut s = Script::new(sc.build());
        assert_eq!(can_activate(&s, sage), extra);
        if let Some(id) = spare {
            s.activate(NAME).tap("Test Copper Tomb", Green);
            assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
            assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                choose(g, id);
                g.pay();
                assert_eq!(g.kind(), ChoiceKind::ExileHistoric { remaining: 5 });
                g.respond(Response::Pick(vec![0]))
                    .respond(Response::Pick(vec![0]))
                    .pass_all();
                assert_eq!(stats(g, sage), (Some(5), Some(4)));
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}

#[test]
fn reject_unchecked_thresholds_and_other_groups() {
    for bad in [
        SAGE.replace("GE5", "GE0"),
        SAGE.replace("GE5", "GEY"),
        SAGE.replace("1+/", "2+/"),
        SAGE.replace("1+/", "1/"),
        SAGE.replace("Card.Historic+with", "Card+with"),
        SAGE.replace("GE5>", "GE5+Flying>"),
        SAGE.replace("Cost$ ExileFromGrave", "Cost$ X ExileFromGrave"),
        SAGE.replace("Cost$ ExileFromGrave", "Cost$ T ExileFromGrave"),
        SAGE.replace("Duration$ Permanent", "Duration$ EndOfTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

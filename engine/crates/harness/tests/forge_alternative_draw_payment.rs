//! D-1581. See docs/rules-notes/d1581-alternative-draw-payment.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const OFFER: &str = "Name:Test River Toll\nManaCost:0\nTypes:Sorcery\n\
A:SP$ GenericChoice | Choices$ Give,Burn | SpellDescription$ Text.\n\
SVar:Give:DB$ Draw | UnlessCost$ Discard<1/Card> | NumCards$ 3 | UnlessPayer$ You | UnlessSwitched$ True | SpellDescription$ Text.\n\
SVar:Burn:DB$ Draw | UnlessCost$ Sac<1/Land> | NumCards$ 3 | UnlessPayer$ You | UnlessSwitched$ True | SpellDescription$ Text.\n\
K:Plot:1 R\nOracle:Text.\\nPlot {1}{R}";
const BARRED: &str = "Name:Test Winter Shoal\nManaCost:no cost\nTypes:Land\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
const GATE: &str = "Name:Test River Arch\nManaCost:2\nTypes:Artifact\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Land | ReplaceWith$ Away | Description$ Text.\n\
SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[OFFER, BARRED, GATE], &[]),
        1581,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Hand, "Test River Toll");
    sc.card(A, Battlefield, "Test Winter Shoal");
    sc.card(B, Battlefield, "Swamp");
    sc
}
#[test]
fn pay_either_way_or_decline_with_one_decision() {
    let mut sc = scene();
    let card = sc.card(A, Hand, "Plains");
    let land = sc.card(A, Battlefield, "Island");
    sc.card(B, Battlefield, "Test River Arch");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, "Test River Toll").unwrap())).join(" ");
    assert!(
        words.contains("discard a card or sacrifice a land. If you do, draw three cards"),
        "{words}"
    );
    s.cast("Test River Toll").pass_all();
    assert_eq!(
        (s.kind(), s.options().len()),
        (ChoiceKind::PayUnlessCost, 3)
    );
    let data = save_json(&s.st);
    let mut gave = Script::new(load_json(&data).unwrap());
    gave.pick(
        "discard",
        |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.discard.is_some()),
    );
    assert_eq!(gave.kind(), ChoiceKind::Discard);
    assert!(player_view(&gave.st, B).decision.is_none());
    assert_eq!(gave.options(), [OptionDesc::Card { card }]);
    gave.pick("card", |_, o| *o == OptionDesc::Card { card });
    assert_eq!(gave.st.zones.hands[0].len(), 3);
    assert!(gave.find(A, Graveyard, "Plains").is_some());
    assert!(gave.st.zones.battlefield.contains(&land));
    let mut burned = Script::new(load_json(&data).unwrap());
    burned.pick(
        "sacrifice",
        |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.sacrifice.is_some()),
    );
    assert_eq!(burned.kind(), ChoiceKind::Sacrifice);
    assert_eq!(burned.options(), [OptionDesc::Card { card: land }]);
    burned.pick("land", |_, o| *o == OptionDesc::Card { card: land });
    assert_eq!(burned.st.zones.hands[0].len(), 4);
    assert!(burned.find(A, Exile, "Island").is_some());
    assert_eq!(
        burned.count(|e| matches!(
            e,
            Event::UnlessPaid {
                player: A,
                paid: true,
                ..
            }
        )),
        1
    );
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.zones.hands[0], [card]);
    assert!(s.st.zones.battlefield.contains(&land));
}
#[test]
fn impossible_payments_are_omitted() {
    for (discard, sacrifice) in [(true, false), (false, true), (false, false)] {
        let mut sc = scene();
        if discard {
            sc.card(A, Hand, "Island");
        }
        if sacrifice {
            sc.card(A, Battlefield, "Island");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test River Toll").pass_all();
        if discard || sacrifice {
            assert_eq!(s.options().len(), 2);
            assert!(s.has(|_,o|matches!(o,OptionDesc::PayCost{cost} if cost.discard.is_some()==discard&&cost.sacrifice.is_some()==sacrifice)));
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.hands[0].len(), usize::from(discard));
    }
}
#[test]
fn unrelated_instructions_and_multiple_prices_stay_blocked() {
    for bad in [
        OFFER.replacen("NumCards$ 3", "NumCards$ 2", 1),
        OFFER.replace("Sac<1/Land>", "Sac<2/Land>"),
        OFFER.replace("UnlessPayer$ You", "UnlessPayer$ Targeted"),
        OFFER.replace("UnlessSwitched$ True", "UnlessSwitched$ False"),
        OFFER.replace("Discard<1/Card>", "Discard<1/Land>"),
        OFFER.replace(
            "Choices$ Give,Burn",
            "Choices$ Give,Burn | FallbackAbility$ Give",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2217. Loyalty and the resolving draw payment are independent.
#[test]
fn cr_606_4_the_controller_can_pay_on_resolution_or_keep_the_new_loyalty() {
    let walker = "Name:Test Copper Guide
ManaCost:2 R
Types:Legendary Planeswalker Chandra
Loyalty:2
A:AB$ GenericChoice | Cost$ AddCounter<2/LOYALTY> | Planeswalker$ True | Choices$ Melt,Drop
SVar:Melt:DB$ Draw | UnlessCost$ Sac<1/Artifact> | UnlessPayer$ You | UnlessSwitched$ True
SVar:Drop:DB$ Draw | UnlessCost$ Discard<1/Card> | UnlessPayer$ You | UnlessSwitched$ True
Oracle:You may sacrifice an artifact or discard a card. If you do, draw a card.";
    let break_it = "Name:Test Copper Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Text.";
    for choice in ["sacrifice", "discard", "decline", "respond", "none"] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[walker, break_it, GATE], &[]),
            2217,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 10);
        }
        let guide = sc.card(A, Battlefield, "Test Copper Guide");
        sc.counters(guide, card_model::CounterKind::LOYALTY, 2);
        let objects = (choice != "none").then(|| {
            (
                sc.card(A, Hand, "Test Copper Dust"),
                sc.card(A, Battlefield, "Test River Arch"),
            )
        });
        let mut s = Script::new(sc.build());
        s.activate("Test Copper Guide").pay();
        assert_eq!(
            s.st.object(guide)
                .counters_of(card_model::CounterKind::LOYALTY),
            4
        );
        if choice == "respond" {
            s.cast("Test Copper Dust")
                .target_object(objects.unwrap().1)
                .pay()
                .pass_all();
        }
        s.pass_all();
        if matches!(choice, "respond" | "none") {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.zones.hands[0].is_empty());
        } else {
            let (spell, relic) = objects.unwrap();
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            assert_eq!(s.options().len(), 3);
            match choice {
                "discard" => {
                    s.pick(
                        "discard",
                        |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.discard.is_some()),
                    )
                    .pick("spell", |_, o| *o == OptionDesc::Card { card: spell });
                }
                "sacrifice" => {
                    s.pick(
                        "sacrifice",
                        |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.sacrifice.is_some()),
                    )
                    .pick("relic", |_, o| *o == OptionDesc::Card { card: relic });
                }
                _ => {
                    s.pick("decline", |_, o| *o == OptionDesc::Decline);
                }
            }
            assert_eq!(s.find(A, Hand, "Forest").is_some(), choice != "decline");
            assert_eq!(
                s.find(A, Battlefield, "Test River Arch").is_none(),
                choice == "sacrifice"
            );
            assert_eq!(
                s.find(A, Hand, "Test Copper Dust").is_none(),
                choice == "discard"
            );
        }
        assert_eq!(
            s.st.object(guide)
                .counters_of(card_model::CounterKind::LOYALTY),
            4
        );
    }
    for bad in [
        walker.replace("Sac<1/Artifact>", "Sac<2/Artifact>"),
        walker.replace("Sac<1/Artifact>", "Sac<1/Artifact> | NumCards$ 2"),
        walker.replace("UnlessSwitched$ True", "UnlessSwitched$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

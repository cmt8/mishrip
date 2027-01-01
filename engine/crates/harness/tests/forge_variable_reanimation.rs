//! D-1343. Exact X and the number of times a permanent was kicked.
use card_model::{OptionalCostKind::Multikicker, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CALL: &str = "Name:Test Canyon Gate\nManaCost:X\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | TargetMin$ X | TargetMax$ X | ValidTgts$ Creature.YouOwn+Outlaw | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nOracle:Text.";
const BELL: &str = "Name:Test Canyon Bell\nManaCost:0\nTypes:Enchantment\nK:Multikicker:1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Raise | TriggerDescription$ Text.\n\
 SVar:Raise:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | TargetMin$ 0 | TargetMax$ Count | ValidTgts$ Creature.YouCtrl\nSVar:Count:Count$TimesKicked\nOracle:Text.";
const ERASE: &str = "Name:Test Desert Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Canyon Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Canyon Red Fox\nManaCost:2\nTypes:Creature Fox Rogue\nPT:2/1\nOracle:";
const BIRD: &str =
    "Name:Test Canyon Red Bird\nManaCost:2\nTypes:Creature Bird Pirate\nPT:1/2\nOracle:";
const RAT: &str = "Name:Test Canyon Red Rat\nManaCost:1\nTypes:Creature Rat\nPT:1/1\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CALL, BELL, ERASE, BREAK, FOX, BIRD, RAT], &[]),
        1343,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Canyon Gate",
            "Test Canyon Bell",
            "Test Desert Wind",
            "Test Canyon Quiet",
        ],
    );
    sc.card(B, Graveyard, "Test Canyon Red Bird");
    sc.card(A, Graveyard, "Island");
    sc
}
#[test]
fn announce_exactly_the_available_outlaws_and_recheck_each() {
    for remove in [true, false] {
        let mut sc = scene();
        let fox = sc.card(A, Graveyard, "Test Canyon Red Fox");
        sc.cards(
            A,
            Graveyard,
            &["Test Canyon Red Bird", "Test Canyon Red Rat"],
        );
        let mut s = Script::new(sc.build());
        let id = s.find(A, Hand, "Test Canyon Gate").unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
        assert!(
            text.contains("x target")
                && text.contains("outlaw")
                && text.contains("your graveyard to the battlefield"),
            "{text}"
        );
        s.cast("Test Canyon Gate");
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
        s.x(2);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
        let before = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![0])).is_err());
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 0])).is_err());
        assert_eq!(s.st.state_hash(), before);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.respond(Response::Pick(vec![0, 1])).pay();
        if remove {
            s.cast("Test Desert Wind").target_object(fox).pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.find(A, Battlefield, "Test Canyon Red Fox").is_some(),
            !remove
        );
        assert!(s.find(A, Battlefield, "Test Canyon Red Bird").is_some());
        assert!(s.find(A, Graveyard, "Test Canyon Red Rat").is_some());
        assert!(s.find(B, Graveyard, "Test Canyon Red Bird").is_some());
    }
}
#[test]
fn the_own_entry_trigger_offers_up_to_the_paid_number_and_survives_its_source() {
    for take in [0usize, 1, 2] {
        let mut sc = scene();
        sc.cards(
            A,
            Graveyard,
            &[
                "Test Canyon Red Bird",
                "Test Canyon Red Rat",
                "Test Canyon Red Fox",
            ],
        );
        let mut s = Script::new(sc.build());
        let id = s.find(A, Hand, "Test Canyon Bell").unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
        assert!(
            text.contains("up to x target") && text.contains("times this enchantment was kicked"),
            "{text}"
        );
        s.cast("Test Canyon Bell");
        assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Multikicker(0)));
        s.respond(Response::Number(2)).pay().pass_all();
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
        assert_eq!(s.options().len(), 3);
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1, 2])).is_err());
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.respond(Response::Pick((0..take).collect()));
        s.cast("Test Canyon Quiet")
            .target("Test Canyon Bell")
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.battlefield.len(), 4 + take);
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
        assert!(s.find(B, Graveyard, "Test Canyon Red Bird").is_some());
    }
}
#[test]
fn zero_targets_and_zero_kicks_are_legal() {
    let mut sc = scene();
    sc.card(A, Graveyard, "Test Canyon Red Rat");
    let mut s = Script::new(sc.build());
    s.cast("Test Canyon Gate").x(0).pay().pass_all();
    s.cast("Test Canyon Bell")
        .respond(Response::Number(0))
        .pay()
        .pass_all();
    if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 0 });
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Canyon Red Rat").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
}
#[test]
fn unrelated_graveyards_and_unlinked_counts_stay_blocked() {
    for card in [
        CALL.replace("YouOwn+", "OppCtrl+"),
        CALL.replace("TargetMin$ X", "TargetMin$ 1"),
        BELL.replace("K:Multikicker:1\n", ""),
        BELL.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        BELL.replace("Card.Self", "Creature.Other+YouCtrl"),
        BELL.replace("Count$TimesKicked", "Count$YourLifeTotal"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

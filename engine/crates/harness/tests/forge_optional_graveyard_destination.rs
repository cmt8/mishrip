//! D-2197. Invented scripts. See docs/rules-notes/d2197-optional-graveyard-destination.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GIFT: &str = "Name:Test Birch Gift\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Optional$ True | ValidTgts$ Permanent.YouOwn | Origin$ Graveyard | Destination$ Battlefield | RememberChanged$ True | ConditionDefined$ Targeted | ConditionPresent$ Card.cmcLE2 | SubAbility$ Keep | SpellDescription$ Text.\n\
 SVar:Keep:DB$ ChangeZone | Defined$ Targeted | Origin$ Graveyard | Destination$ Hand | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0 | SubAbility$ Heal\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 4 | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BIRD: &str =
    "Name:Test Birch Bird\nManaCost:X 2\nTypes:Creature Bird\nPT:1/1\nK:Shroud\nOracle:Text.";
const AURA: &str =
    "Name:Test Birch Wind\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const BELL: &str = "Name:Test Birch Bell\nManaCost:3\nTypes:Artifact\nOracle:Text.";
const EXILE: &str = "Name:Test Birch Ash\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GIFT, BIRD, AURA, BELL, EXILE], &[]),
        2197,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Birch Gift");
    sc.card(A, Graveyard, "Test Birch Ash");
    sc.card(B, Graveyard, "Test Birch Bird");
    sc
}

#[test]
fn the_threshold_limits_destinations_and_life_gain_follows_the_move() {
    for (card, place) in [
        ("Test Birch Bird", Hand),
        ("Test Birch Bird", Battlefield),
        ("Forest", Battlefield),
        ("Test Birch Bell", Hand),
    ] {
        let mut sc = scene();
        let id = sc.card(A, Graveyard, card);
        let mut s = Script::new(sc.build());
        let initial = s.st.player(A).life;
        let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Birch Gift").unwrap())).join(" ");
        assert!(
            text.contains("mana value")
                && text.contains("battlefield instead")
                && text.contains("gain 4 life"),
            "{text}"
        );
        s.cast("Test Birch Gift");
        assert_eq!(s.options().len(), 1);
        s.target_object(id).pass_all();
        if card != "Test Birch Bell" {
            assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
            assert_eq!(s.options().len(), 2);
            assert_eq!(s.st.player(A).life, initial);
            let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut resumed] {
                g.pick("destination", |_,o| matches!(o,OptionDesc::Instruction{index,..} if *index == u8::from(place == Battlefield)));
            }
            assert_eq!(s.st.state_hash(), resumed.st.state_hash());
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, place, card).is_some());
        assert_eq!(s.st.player(A).life, initial + 4);
        assert_eq!(
            s.count(|e| matches!(e, Event::ZoneChange{old,..} if *old==id)),
            1
        );
    }
}

#[test]
fn an_illegal_target_also_loses_the_life_gain() {
    let mut sc = scene();
    let id = sc.card(A, Graveyard, "Test Birch Bird");
    sc.card(B, Hand, "Test Birch Ash");
    let mut s = Script::new(sc.build());
    let initial = s.st.player(A).life;
    s.cast("Test Birch Gift")
        .target_object(id)
        .pass()
        .cast("Test Birch Ash")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Birch Bird").is_some());
    assert_eq!(s.st.player(A).life, initial);
}

#[test]
fn an_aura_needs_an_enchantable_host_only_for_battlefield_entry() {
    for creature in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Graveyard, "Test Birch Wind");
        let host = creature.then(|| sc.card(B, Battlefield, "Test Birch Bird"));
        let mut s = Script::new(sc.build());
        let initial = s.st.player(A).life;
        s.cast("Test Birch Gift").target_object(id).pass_all();
        assert_eq!(s.options().len(), 1 + usize::from(creature));
        s.pick(
            "destination",
            |_, o| matches!(o,OptionDesc::Instruction{index,..} if *index == u8::from(creature)),
        );
        if let Some(host) = host {
            if s.kind() == ChoiceKind::AuraHost {
                s.pick("host", |_, o| *o == OptionDesc::Card { card: host });
            }
            let aura = s.find(A, Battlefield, "Test Birch Wind").unwrap();
            assert_eq!(s.st.object(aura).attached_to, Some(host));
        } else {
            assert!(s.find(A, Hand, "Test Birch Wind").is_some());
        }
        assert_eq!(s.st.player(A).life, initial + 4);
    }
}

#[test]
fn both_moves_require_the_same_target_and_complementary_conditions() {
    for bad in [
        GIFT.replace("Permanent.YouOwn", "Card.YouOwn"),
        GIFT.replace("Card.cmcLE2", "Card.cmcLT2"),
        GIFT.replace("Optional$ True", "Optional$ False"),
        GIFT.replace("RememberChanged$ True", "RememberChanged$ False"),
        GIFT.replace("ConditionCompare$ EQ0", "ConditionCompare$ GE1"),
        GIFT.replace("Defined$ Targeted | Origin", "Defined$ Remembered | Origin"),
        GIFT.replace("Destination$ Hand", "Destination$ Library"),
        GIFT.replace("LifeAmount$ 4", "LifeAmount$ 4 | Defined$ Opponent"),
        GIFT.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

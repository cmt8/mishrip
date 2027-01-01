//! D-387. Invented games. See docs/rules-notes/d387-other-entering-permanents.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const BEACON: &str = "Name:Test Peak Beacon\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | ValidCard$ Mountain.YouCtrl | Origin$ Any | Destination$ Battlefield | Execute$ Spark | IsPresent$ Mountain.YouCtrl | PresentCompare$ GE3 | NoResolvingCheck$ True | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Spark:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | ConditionPresent$ Mountain.YouCtrl+!TriggeredCard | ConditionCompare$ GE2 | OptionalDecider$ You\nOracle:Text.";
const PEAK: &str = "Name:Test Peak\nManaCost:no cost\nTypes:Land Mountain\nOracle:";
const FALL: &str = "Name:Test Peak Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
const WOLF: &str = "Name:Test Peak Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:1/1\nOracle:";
const PACK: &str = "Name:Test Peak Pack\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";

fn setup(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, PEAK, FALL, WOLF, PACK], &[]),
        387,
    );
    sc.turn(P, Step::PrecombatMain);
    for p in [P, Q] {
        sc.library(p, "Forest", 8);
    }
    sc.card(P, Battlefield, "Test Peak Beacon");
    sc
}

#[test]
fn count_only_your_other_matching_permanents_before_choosing_targets() {
    for others in [1, 2, 3] {
        let mut sc = setup(BEACON);
        sc.cards(P, Battlefield, &vec!["Mountain"; others]);
        sc.card(Q, Battlefield, "Mountain");
        let card = sc.card(P, Hand, "Test Peak");
        let mut s = Script::new(sc.build());
        let source = s.find(P, Battlefield, "Test Peak Beacon").unwrap();
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("if you control at least two other Mountains"),
            "{words}"
        );
        s.pick("play", |_, o| *o == OptionDesc::PlayLand { card });
        if others < 2 {
            assert!(s.st.stack.is_empty());
        } else {
            assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
            s.target_player(Q).pass_all();
            assert_eq!(s.kind(), ChoiceKind::MayAbility);
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.player(Q).life, 40);
        }
    }
}

#[test]
fn losing_the_entrant_is_different_from_losing_another_match() {
    for lost_entrant in [true, false] {
        let mut sc = setup(BEACON);
        let another = sc.card(P, Battlefield, "Mountain");
        sc.card(P, Battlefield, "Mountain");
        let card = sc.card(P, Hand, "Test Peak");
        sc.card(P, Hand, "Test Peak Fall");
        let mut s = Script::new(sc.build());
        s.pick("play", |_, o| *o == OptionDesc::PlayLand { card })
            .target_player(Q);
        let entrant = s.find(P, Battlefield, "Test Peak").unwrap();
        s.cast("Test Peak Fall")
            .target_object(if lost_entrant { entrant } else { another })
            .pay()
            .pass_all();
        let mark = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            if lost_entrant {
                assert_eq!(g.kind(), ChoiceKind::MayAbility);
                g.pick("accept", |_, o| *o == OptionDesc::Accept);
            }
            assert!(g.st.stack.is_empty());
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(g.st.player(Q).life, if lost_entrant { 38 } else { 40 });
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn simultaneous_entrants_are_each_others_matches() {
    let watch = BEACON
        .replace("Mountain.YouCtrl", "Creature.YouCtrl")
        .replace(
            "DB$ DealDamage | ValidTgts$ Any | NumDmg$ 2",
            "DB$ GainLife | LifeAmount$ 1",
        )
        .replace(" | OptionalDecider$ You", "");
    let mut sc = setup(&watch);
    sc.cards(P, Graveyard, &["Test Peak Wolf"; 3]);
    sc.card(P, Hand, "Test Peak Pack");
    let mut s = Script::new(sc.build());
    s.cast("Test Peak Pack").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1, 2]));
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(P).life, 43);
}

#[test]
fn mismatched_subjects_bounds_and_unlinked_instructions_stay_blocked() {
    for bad in [
        BEACON.replace("GE2", "GE3"),
        BEACON.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        BEACON.replace("GE2", "LE2"),
        BEACON.replace("ConditionPresent$ Mountain", "ConditionPresent$ Forest"),
        BEACON.replace("ValidCard$ Mountain", "ValidCard$ Forest"),
        BEACON.replace("NoResolvingCheck$ True | ", ""),
        BEACON.replace(
            "ConditionCompare$ GE2",
            "ConditionCompare$ GE2 | ConditionDefined$ Self",
        ),
        BEACON.replace("Mountain.YouCtrl", "Mountain.OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

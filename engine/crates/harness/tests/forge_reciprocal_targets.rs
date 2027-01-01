//! D-2137. CR 104.4b, 109.2, 603.3, 608.2b, 733.4.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Amber Sentinel";
const WATCH: &str = "Name:Test Amber Sentinel\nManaCost:2 R\nTypes:Creature Fox\nPT:2/2\n\
T:Mode$ BecomesTarget | ValidTarget$ Fox.inZoneBattlefield+YouCtrl | ValidSource$ SpellAbility.OppCtrl | TriggerZones$ Battlefield | Execute$ Break | TriggerDescription$ Text.\n\
SVar:Break:DB$ Destroy | ValidTgts$ Permanent.nonLand | TargetsWithDefinedController$ TriggeredSourceController | TgtPrompt$ Choose a target\nOracle:Text.";
const TAP: &str = "Name:Test Light Dust\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const WAND: &str = "Name:Test Brass Wand\nManaCost:1\nTypes:Artifact\nA:AB$ Tap | Cost$ T | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const THEFT: &str = "Name:Test Fine Trade\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SONG: &str = "Name:Test Amber Chime\nManaCost:1\nTypes:Kindred Artifact Fox\nOracle:";
const BIRD: &str = "Name:Test Fair Kite\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const STONE: &str = "Name:Test Hidden Stone\nManaCost:1\nTypes:Artifact\nK:Shroud\nOracle:Shroud";
const BLOCK: &str = "Name:Test Guarded Doe\nManaCost:2\nTypes:Creature Elk\nPT:2/2\nK:Protection from red\nOracle:Protection from red";
const SIGNAL: &str = "Name:Test Dawn Signal\nManaCost:1\nTypes:Kindred Artifact Fox\n\
T:Mode$ SpellCast | ValidCard$ Instant | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | ValidTgts$ Player | LifeAmount$ 2\nOracle:Text.";
fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![WATCH, TAP, WAND, THEFT, SONG, BIRD, STONE, BLOCK, SIGNAL];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[]),
        2137,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Battlefield, "Forest");
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Light Dust");
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id))
}
#[test]
fn an_opposing_ability_targeting_a_kindred_artifact_only_exposes_its_controllers_nonlands() {
    let mut sc = scene(&[]);
    let source = sc.card(B, Battlefield, NAME);
    let chime = sc.card(B, Battlefield, "Test Amber Chime");
    let wand = sc.card(A, Battlefield, "Test Brass Wand");
    sc.card(C, Battlefield, "Test Fair Kite");
    sc.card(A, Battlefield, "Test Hidden Stone");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Fox you control") && text.contains("nonland permanent that player controls"),
        "{text}"
    );
    s.activate("Test Brass Wand").target_object(chime).pay();
    assert_eq!(s.who(), B);
    assert!(offered(&s, wand));
    assert_eq!(s.options().len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_object(wand).pass_all().pass_all();
        assert!(g.find(A, Graveyard, "Test Brass Wand").is_some());
        assert!(g.st.object(chime).tapped);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn a_change_of_control_makes_the_reply_target_illegal() {
    let mut sc = scene(&[]);
    let source = sc.card(B, Battlefield, NAME);
    let bird = sc.card(A, Battlefield, "Test Fair Kite");
    sc.card(C, Hand, "Test Fine Trade");
    let mut s = Script::new(sc.build());
    s.cast("Test Light Dust")
        .target_object(source)
        .target_object(bird)
        .pass()
        .pass()
        .cast("Test Fine Trade")
        .target_object(bird)
        .pass_all()
        .pass_all();
    assert_eq!(controller_of(&s.st, bird), C);
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}
#[test]
fn a_different_controller_or_an_unwatched_subtype_does_not_trigger() {
    for p in [A, B, C] {
        let mut sc = scene(&[]);
        sc.card(B, Battlefield, NAME);
        sc.card(A, Battlefield, "Test Brass Wand");
        let id = sc.card(
            p,
            Battlefield,
            if p == B {
                "Test Fair Kite"
            } else {
                "Test Amber Chime"
            },
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Light Dust").target_object(id);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 1);
    }
}
#[test]
fn two_forced_directions_end_the_game_before_the_stack_grows() {
    let mut sc = scene(&[]);
    sc.cards(
        A,
        Battlefield,
        &[NAME, "Test Guarded Doe", "Test Amber Chime"],
    );
    sc.cards(B, Battlefield, &[NAME, "Test Hidden Stone"]);
    sc.card(C, Battlefield, "Test Fair Kite");
    let chime = sc.card(B, Battlefield, "Test Amber Chime");
    let mut s = Script::new(sc.build());
    s.cast("Test Light Dust").target_object(chime);
    assert!(matches!(
        s.events.last(),
        Some(Event::GameOver { winner: None })
    ));
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn a_legal_nonmatching_target_on_either_side_keeps_the_choice_available() {
    for p in [A, B] {
        let mut sc = scene(&[]);
        let source = sc.card(B, Battlefield, NAME);
        let reply = sc.card(A, Battlefield, NAME);
        let bird = sc.card(p, Battlefield, "Test Fair Kite");
        let mut s = Script::new(sc.build());
        s.cast("Test Light Dust").target_object(source);
        assert_eq!(s.who(), B);
        if p == B {
            s.target_object(reply);
            assert_eq!(s.who(), A);
        }
        assert!(offered(&s, bird));
        s.target_object(bird).pass_all();
        assert!(s.find(p, Graveyard, "Test Fair Kite").is_some());
        assert!(s.st.result.is_none());
    }
}

#[test]
fn no_target_on_one_side_removes_the_trigger_instead_of_looping() {
    let hidden = WATCH
        .replace(NAME, "Test Hidden Sentinel")
        .replace("PT:2/2", "PT:2/2\nK:Hexproof");
    let mut sc = scene(&[&hidden]);
    sc.card(A, Battlefield, "Test Hidden Sentinel");
    let source = sc.card(B, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Light Dust").target_object(source);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert!(s.st.object(source).tapped);
}
#[test]
fn a_once_per_turn_watch_ends_the_chain_normally() {
    let single = WATCH
        .replace(NAME, "Test One Sentinel")
        .replace("Execute$ Break", "ActivationLimit$ 1 | Execute$ Break");
    let mut sc = scene(&[&single]);
    let reply = sc.card(A, Battlefield, NAME);
    let source = sc.card(B, Battlefield, "Test One Sentinel");
    let mut s = Script::new(sc.build());
    s.cast("Test Light Dust")
        .target_object(source)
        .target_object(reply)
        .target_object(source);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert!(s.st.stack.is_empty() && s.st.result.is_none());
    assert!(s.find(B, Graveyard, "Test One Sentinel").is_some());
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn an_earlier_unrelated_trigger_still_gets_a_real_target_choice() {
    let mut sc = scene(&[]);
    sc.cards(A, Battlefield, &[NAME, "Test Dawn Signal"]);
    let source = sc.card(B, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Light Dust").target_object(source);
    assert_eq!(s.who(), A);
    assert!(s.st.result.is_none());
    s.target_player(C);
    assert!(matches!(
        s.events.last(),
        Some(Event::GameOver { winner: None })
    ));
}
#[test]
fn two_simultaneous_triggers_must_still_be_ordered_and_both_get_choices() {
    let mut sc = scene(&[]);
    let source = sc.card(B, Battlefield, NAME);
    sc.card(B, Battlefield, NAME);
    let bird = sc.card(A, Battlefield, "Test Fair Kite");
    let wand = sc.card(A, Battlefield, "Test Brass Wand");
    let mut s = Script::new(sc.build());
    s.cast("Test Light Dust").target_object(source);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    s.target_object(bird).target_object(wand);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all();
    assert!(s.find(A, Graveyard, "Test Fair Kite").is_some());
    assert!(s.find(A, Graveyard, "Test Brass Wand").is_some());
}

#[test]
fn repeated_elective_targets_never_become_a_mandatory_loop() {
    let mut sc = scene(&[]);
    let source = sc.card(B, Battlefield, NAME);
    let reply = sc.card(A, Battlefield, NAME);
    let bird = sc.card(B, Battlefield, "Test Fair Kite");
    let mut s = Script::new(sc.build());
    s.cast("Test Light Dust").target_object(source);
    for _ in 0..4 {
        s.target_object(reply).target_object(source);
        assert!(s.st.result.is_none());
    }
    s.target_object(reply).target_object(bird).pass_all();
    assert!(s.find(B, Graveyard, "Test Fair Kite").is_some());
}

#[test]
fn a_repeated_ward_order_cannot_hide_a_forced_reply() {
    let warded = WATCH
        .replace(NAME, "Test Guarded Sentinel")
        .replace("PT:2/2", "PT:2/2\nK:Ward:1");
    let mut sc = scene(&[&warded]);
    let victim = sc.card(B, Battlefield, "Test Guarded Sentinel");
    let reply = sc.card(A, Battlefield, "Test Guarded Sentinel");
    let mut s = Script::new(sc.build());
    s.cast("Test Light Dust").target_object(victim);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    let ret=s.options().iter().position(|o|matches!(o,OptionDesc::Trigger {ability,..} if matches!(s.st.catalog.ability(*ability),card_model::AbilityDef::Triggered{when:card_model::Trigger::PermanentTargeted{..},..}))).unwrap();
    s.respond(Response::Order(vec![ret, 1 - ret]));
    assert_eq!(s.who(), B);
    s.target_object(reply);
    assert!(matches!(
        s.events.last(),
        Some(Event::GameOver { winner: None })
    ));
    assert_eq!(s.st.stack.len(), 3);
}

#[test]
fn an_unbound_controller_an_optional_target_and_changed_zone_are_blocked() {
    for bad in [
        WATCH.replace("TriggeredSourceController", "UnknownPlayer"),
        WATCH.replace("Permanent.nonLand", "Permanent"),
        WATCH.replace("inZoneBattlefield", "inZoneHand"),
        WATCH.replace("Permanent.nonLand", "Permanent.nonLand | TargetMin$ 0"),
        WATCH.replace("SpellAbility.OppCtrl", "SpellAbility.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

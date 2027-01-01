//! D-2805. CR 109.5, 205.2a, 603.3a,d, 603.6a, 608.2b,h, 701.12, 702.11b and 707.10.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::controller_of,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const TIDE: &str = "Test Bay Tide";
const FOX: &str = "Test Bay Fox";
const FISH: &str = "Test Bay Fish";
const STONE: &str = "Test Bay Stone";
const POND: &str = "Test Bay Pond";
const ECHO: &str = "Test Bay Echo";
const STEAL: &str = "Test Bay Claim";
const KILL: &str = "Test Bay Fall";
const MIST: &str = "Test Bay Mist";
const WATCH: &str = "Name:Test Bay Tide\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Artifact,Creature,Enchantment | TriggerZones$ Battlefield | Execute$ Trade | TriggerDescription$ Text.\n\
SVar:Trade:DB$ ExchangeControl | Defined$ TriggeredCard | TargetingPlayer$ TriggeredCardController | TargetsWithDefinedController$ NonTriggeredCardController | ValidTgts$ Permanent | TargetsWithSharedCardType$ TriggeredCard\nOracle:Text.";
const COPY: &str = "Name:Test Bay Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated,Triggered,Instant,Sorcery | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target activated or triggered ability or instant or sorcery spell. You may choose new targets for the copy.";
const TAKE: &str = "Name:Test Bay Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FALL: &str = "Name:Test Bay Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ALTER: &str = "Name:Test Bay Mist\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Types$ Enchantment | RemoveCardTypes$ True | RemoveCreatureTypes$ True | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(4),
        forge_test_catalog(
            &[
                WATCH,
                COPY,
                TAKE,
                FALL,
                ALTER,
                "Name:Test Bay Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:",
                "Name:Test Bay Fish\nManaCost:0\nTypes:Creature Fish\nPT:1/1\nK:Hexproof\nOracle:Hexproof",
                "Name:Test Bay Stone\nManaCost:no cost\nTypes:Artifact Land\nOracle:",
                "Name:Test Bay Pond\nManaCost:0\nTypes:Enchantment\nOracle:",
            ],
            &[],
        ),
        2805,
    );
    sc.turn(B, Step::PostcombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 9);
    }
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(o)} if *o==id))
}
#[test]
fn entering_permanents_controller_chooses_but_hexproof_checks_the_trigger_controller() {
    let mut sc = scene();
    let tide = sc.card(A, Battlefield, TIDE);
    let allowed = sc.card(A, Battlefield, FISH);
    let own = sc.card(B, Battlefield, FOX);
    let protected = sc.card(C, Battlefield, FISH);
    let other = sc.card(D, Battlefield, FOX);
    sc.card(B, Hand, FOX);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(tide)).join(" ");
    assert!(
        text.contains("its controller chooses target permanent")
            && text.contains("shares a card type"),
        "{text}"
    );
    s.cast(FOX).pass_all();
    assert_eq!(
        (s.who(), s.kind()),
        (B, ChoiceKind::ChooseTargets { slot: 0 })
    );
    assert!(offered(&s, allowed) && offered(&s, other));
    assert!(!offered(&s, own) && !offered(&s, protected));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(allowed);
        let so = &g.st.stack[0];
        assert_eq!((so.controller, so.facts.player), (A, Some(B)));
        let entrant = so.subject.unwrap();
        g.pass_all();
        assert_eq!(
            (controller_of(&g.st, entrant), controller_of(&g.st, allowed)),
            (A, B)
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn entering_watchers_see_themselves_and_artifact_lands_share_a_type_with_lands() {
    let mut sc = scene();
    let pond = sc.card(A, Battlefield, POND);
    sc.card(B, Hand, TIDE);
    sc.card(B, Hand, STONE);
    let forest = sc.card(D, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(TIDE).pass_all().target_object(pond).pass_all();
    let tide = s.find(B, Battlefield, TIDE).unwrap();
    assert_eq!(controller_of(&s.st, tide), A);
    s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
    assert_eq!(s.who(), B);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(forest)
        }]
    );
    s.target_object(forest).pass_all();
    assert_eq!(controller_of(&s.st, forest), B);
}
fn response() -> (Script, ObjectId, ObjectId) {
    let mut sc = scene();
    sc.card(A, Battlefield, TIDE);
    let chosen = sc.card(D, Battlefield, FOX);
    sc.cards(B, Hand, &[FOX, STEAL, KILL, MIST]);
    sc.cards(C, Hand, &[STEAL, ECHO]);
    let mut s = Script::new(sc.build());
    s.cast(FOX).pass_all().target_object(chosen);
    let entrant = s.st.stack[0].subject.unwrap();
    (s, entrant, chosen)
}
#[test]
fn no_legal_choice_removes_the_mandatory_trigger() {
    let mut sc = scene();
    sc.card(A, Battlefield, TIDE);
    sc.card(B, Hand, FOX);
    sc.card(B, Battlefield, FISH);
    let mut s = Script::new(sc.build());
    s.cast(FOX).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn lost_type_or_controller_invalidates_the_target_but_lost_entrant_only_prevents_exchange() {
    for (reply, lose_entrant) in [(STEAL, false), (MIST, true), (KILL, true), (KILL, false)] {
        let (mut s, entrant, chosen) = response();
        let id = if lose_entrant { entrant } else { chosen };
        s.cast(reply).target_object(id).pass_all().pass_all();
        let fizzled = s.count(|e| matches!(e, Event::Fizzled { .. }));
        assert_eq!(
            fizzled,
            usize::from(!(reply == KILL && lose_entrant)),
            "{reply}"
        );
        if lose_entrant {
            assert_eq!(controller_of(&s.st, chosen), D);
        } else {
            assert_eq!(controller_of(&s.st, entrant), B);
        }
    }
}
#[test]
fn exchange_the_actual_controllers_when_the_entrant_changes_hands() {
    let (mut s, entrant, chosen) = response();
    s.pass().cast(STEAL).target_object(entrant).pass_all();
    assert_eq!(controller_of(&s.st, entrant), C);
    s.pass_all();
    assert_eq!(
        (controller_of(&s.st, entrant), controller_of(&s.st, chosen)),
        (D, C)
    );
}
#[test]
fn a_copy_can_retarget_and_the_first_choice_still_refers_to_the_original_chooser() {
    let mut sc = scene();
    sc.card(A, Battlefield, TIDE);
    let target = sc.card(D, Battlefield, FOX);
    let fresh = sc.card(C, Battlefield, FOX);
    let own = sc.card(B, Battlefield, FOX);
    sc.card(B, Hand, FOX);
    sc.card(C, Hand, ECHO);
    let mut s = Script::new(sc.build());
    s.cast(FOX).pass_all().target_object(target);
    let entrant = s.st.stack[0].subject.unwrap();
    let trigger = s.st.stack[0].id;
    s.pass().cast(ECHO).target_object(trigger).pass_all();
    assert_eq!(s.who(), C);
    assert!(offered(&s, fresh) && !offered(&s, own));
    s.target_object(fresh).pass_all().pass_all();
    assert_eq!(
        (
            controller_of(&s.st, entrant),
            controller_of(&s.st, target),
            controller_of(&s.st, fresh)
        ),
        (D, C, B)
    );
}
#[test]
fn partial_or_wrong_player_instructions_are_not_silently_accepted() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in [
        WATCH.replace(
            "TargetingPlayer$ TriggeredCardController",
            "TargetingPlayer$ You",
        ),
        WATCH.replace(
            "TargetsWithDefinedController$ NonTriggeredCardController",
            "TargetsWithDefinedController$ You",
        ),
        WATCH.replace(
            "TargetsWithSharedCardType$ TriggeredCard",
            "TargetsWithSharedCardType$ Self",
        ),
        WATCH.replace("ValidTgts$ Permanent", "ValidTgts$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

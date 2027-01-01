//! D-1052. CR 111.2, 608.2b, 702.192, 707.2.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GIFT: &str = "Name:Test Gift\nManaCost:0\nTypes:Sorcery Lesson\n\
A:SP$ Pump | ValidTgts$ Player | SubAbility$ Spawn | SpellDescription$ Text.\n\
SVar:Spawn:DB$ CopyPermanent | ValidTgts$ Creature.YouCtrl | Controller$ ParentTarget\n\
K:Paradigm\nOracle:Target player creates a token that's a copy of target creature you control.\\nParadigm";
const BEAR: &str = "Name:Test Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:Text.";
const BIRD: &str = "Name:Test Gull\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:Text.";
const DOUBLER: &str = "Name:Test Twins\nManaCost:2\nTypes:Enchantment\n\
R:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const HIDE: &str = "Name:Test Shelter\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GIFT, BEAR, BIRD, DOUBLER, HIDE, LIFT], &[]),
        1052,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Gift");
    sc
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| s.st.object(*id).is_token)
        .collect()
}
#[test]
fn the_receiver_owns_and_doubles_the_tokens_but_the_caster_supplies_the_model() {
    let mut sc = scene();
    let bear = sc.card(A, Battlefield, "Test Bear");
    sc.tapped(bear);
    sc.counters(bear, CounterKind::PlusOne, 3);
    sc.card(B, Battlefield, "Test Twins");
    sc.card(B, Battlefield, "Test Gull");
    let mut s = Script::new(sc.build());
    let card = s.find(A, Hand, "Test Gift").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("Target player creates") && text.contains("target creature you control"),
        "{text}"
    );
    s.cast("Test Gift").target_player(B);
    assert_eq!(
        s.options(),
        &[OptionDesc::Target {
            target: Target::Object(bear)
        }]
    );
    s.target_object(bear);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(tokens(&s).len(), 2);
    for id in tokens(&s) {
        assert_eq!(s.st.object(id).owner, B);
        let c = chars(&s.st, id);
        assert_eq!((c.controller, c.power), (B, Some(2)));
        assert_eq!(c.name, "Test Bear");
        assert!(!s.st.object(id).tapped);
    }
    assert!(s.find(A, Exile, "Test Gift").is_some());
    assert_eq!(s.st.delayed.len(), 1);
}
#[test]
fn a_single_legal_target_still_resolves_but_cannot_create_a_copy() {
    for (remove, hide) in [(true, false), (false, true), (true, true)] {
        let mut sc = scene();
        let bear = sc.card(A, Battlefield, "Test Bear");
        sc.card(B, Hand, "Test Shelter");
        sc.card(A, Hand, "Test Lift");
        let mut s = Script::new(sc.build());
        s.cast("Test Gift").target_player(B).target_object(bear);
        if remove {
            s.cast("Test Lift").target_object(bear).pass_all();
        }
        if hide {
            s.pass().cast("Test Shelter").pass_all();
        }
        s.pass_all();
        assert!(tokens(&s).is_empty());
        let resolved = !(hide && remove);
        assert_eq!(s.find(A, Exile, "Test Gift").is_some(), resolved);
        assert_eq!(s.find(A, Graveyard, "Test Gift").is_some(), !resolved);
        assert_eq!(s.st.delayed.len(), usize::from(resolved));
    }
}
#[test]
fn a_later_paradigm_cast_chooses_fresh_targets() {
    let mut sc = scene();
    let bear = sc.card(A, Battlefield, "Test Bear");
    let gull = sc.card(A, Battlefield, "Test Gull");
    let mut s = Script::new(sc.build());
    s.cast("Test Gift")
        .target_player(B)
        .target_object(bear)
        .pass_all();
    for _ in 0..120 {
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.respond(Response::Pick(vec![0]))
        .target_player(A)
        .target_object(gull)
        .pass_all();
    assert_eq!(tokens(&s).len(), 2);
    assert!(
        tokens(&s)
            .into_iter()
            .any(|id| s.st.object(id).owner == A && chars(&s.st, id).name == "Test Gull")
    );
    assert_eq!(s.st.delayed.len(), 1);
}
#[test]
fn reject_other_controllers_optional_targets_and_unrelated_amounts() {
    for bad in [
        GIFT.replace("ParentTarget", "Remembered"),
        GIFT.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        GIFT.replace("Creature.YouCtrl", "Player"),
        GIFT.replace(
            "SubAbility$ Spawn",
            "TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Spawn",
        ),
        GIFT.replace(
            "Controller$ ParentTarget",
            "Controller$ ParentTarget | NumCopies$ 2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

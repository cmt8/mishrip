//! D-2407. CR 508.3d, 608.2h, 701.10e, 712.3 (2026-11-06).
use card_model::{CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HERO: &str = "Name:Test Quiet Guard\nManaCost:0\nTypes:Legendary Creature Human\nPT:1/2\nAlternateMode:Modal\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Begin | TriggerDescription$ Text.\n\
 SVar:Begin:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ 1 | TargetMin$ 0 | TargetMax$ 2 | ValidTgts$ Creature\n\
 A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ Transform | SorcerySpeed$ True | SpellDescription$ Text.\nOracle:Text.\n\nALTERNATE\n\n\
 Name:Test Summer Guard\nManaCost:0\nTypes:Legendary Creature Spider Human\nPT:3/3\nK:First Strike\nK:Haste\n\
 A:AB$ PutCounter | Cost$ 1 | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Veil | SpellDescription$ Text.\n\
 SVar:Veil:DB$ Pump | Defined$ Self | KW$ Hexproof | SubAbility$ Clear\n\
 SVar:Clear:DB$ Animate | Defined$ Self | Colors$ Colorless | OverwriteColors$ True\n\
 T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Grow | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ MultiplyCounter | Defined$ Valid Spider.YouCtrl,Creature.Legendary+YouCtrl | Multiplier$ 2\nOracle:Text.";
const SPIDER: &str = "Name:Test Web Weaver\nManaCost:0\nTypes:Creature Spider\nPT:1/2\nOracle:";
const KINDRED: &str = "Name:Test Silk Song\nManaCost:1\nTypes:Kindred Enchantment Spider\nOracle:";
const CAPTAIN: &str =
    "Name:Test Hill Captain\nManaCost:0\nTypes:Legendary Creature Cat\nPT:1/2\nOracle:";
const ROCK: &str = "Name:Test Hill Pennant\nManaCost:1\nTypes:Legendary Artifact\nOracle:";
const MOUSE: &str = "Name:Test Hill Mouse\nManaCost:0\nTypes:Creature Mouse\nPT:1/1\nOracle:";
const TAKE: &str = "Name:Test Exchange Colors\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[HERO, SPIDER, KINDRED, CAPTAIN, ROCK, MOUSE, TAKE], &[]),
        2407,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn attack(s: &mut Script, ids: &[ObjectId]) {
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    let mut attacking = 0;
    while s.kind() == ChoiceKind::DeclareAttackers {
        let pick = s.options().iter().position(
            |o| matches!(o, OptionDesc::Attack { attacker, defender: B } if ids.contains(attacker)),
        );
        attacking += usize::from(pick.is_some());
        s.respond(Response::Pick(pick.into_iter().collect()));
    }
    assert_eq!(attacking, ids.len());
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn one_trigger_doubles_each_counter_kind_once_even_on_the_source() {
    let mut sc = scene();
    let guard = sc.card(A, Battlefield, "Test Quiet Guard");
    let spider = sc.card(A, Battlefield, "Test Web Weaver");
    let song = sc.card(A, Battlefield, "Test Silk Song");
    let captain = sc.card(A, Battlefield, "Test Hill Captain");
    let rock = sc.card(A, Battlefield, "Test Hill Pennant");
    let mouse = sc.card(A, Battlefield, "Test Hill Mouse");
    let enemy = sc.card(B, Battlefield, "Test Web Weaver");
    let flying = C::of_keyword(Keyword::Flying).unwrap();
    for id in [guard, spider, song, captain, rock, mouse, enemy] {
        sc.counters(id, C::PlusOne, 2);
    }
    sc.counters(guard, flying, 1);
    sc.counters(spider, flying, 3);
    let mut s = Script::new(sc.build());
    s.activate("Test Quiet Guard").pass_all();
    assert!(chars(&s.st, guard).has_subtype("Spider"));
    let text = rules_text(s.st.card_def(guard)).join(" ");
    assert!(
        text.contains("double the number of each kind of counter")
            && text.contains("Spider")
            && text.contains("legendary creature you control"),
        "{text}"
    );
    attack(&mut s, &[spider, mouse]);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    for id in [guard, spider, song, captain] {
        assert_eq!(s.st.object(id).counters_of(C::PlusOne), 4, "{id:?}");
    }
    for id in [rock, mouse, enemy] {
        assert_eq!(s.st.object(id).counters_of(C::PlusOne), 2, "{id:?}");
    }
    assert_eq!(s.st.object(guard).counters_of(flying), 2);
    assert_eq!(s.st.object(spider).counters_of(flying), 6);
}

#[test]
fn controller_and_counter_totals_are_checked_on_resolution() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Quiet Guard", "Test Exchange Colors"]);
    sc.card(A, Battlefield, "Forest");
    let spider = sc.card(B, Battlefield, "Test Web Weaver");
    sc.counters(spider, C::PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.cast_face("Test Summer Guard").pass_all();
    let hero = s.find(A, Battlefield, "Test Summer Guard").unwrap();
    attack(&mut s, &[hero]);
    s.cast("Test Exchange Colors")
        .target_object(spider)
        .pass_all()
        .activate("Test Summer Guard")
        .pay()
        .pass_all();
    assert_eq!(s.st.object(hero).counters_of(C::PlusOne), 1);
    assert!(chars(&s.st, hero).has(Keyword::Hexproof));
    s.pass_all();
    assert_eq!(s.st.object(hero).counters_of(C::PlusOne), 2);
    assert_eq!(s.st.object(spider).counters_of(C::PlusOne), 2);
}

#[test]
fn unknown_branches_and_non_doubling_multipliers_are_rejected() {
    for bad in [
        HERO.replace(
            "Creature.Legendary+YouCtrl",
            "Creature.UnrecognizedProperty+YouCtrl",
        ),
        HERO.replace("Spider.YouCtrl", "Card.Self"),
        HERO.replace("Multiplier$ 2", "Multiplier$ 3"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

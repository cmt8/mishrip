//! D-1706. See docs/rules-notes/d1706-every-land-type.md.
use card_model::{CounterKind, CounterName, LAND_TYPES, Supertype, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, mana::ManaType as M,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const LENS: &str = "Name:Test Silver Lens\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.\n\
SVar:Mark:DB$ PutCounter | ValidTgts$ Land | TargetMin$ 0 | TargetMax$ 1 | CounterType$ PRISM | CounterNum$ 1 | SubAbility$ Next\n\
SVar:Next:DB$ PutCounter | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | CounterType$ PRISM | CounterNum$ 1\n\
S:Mode$ Continuous | Affected$ Land.counters_GE1_PRISM | AddType$ AllBasicLandType & AllNonBasicLandType | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Creature.nonLand+counters_GE1_PRISM | AddAllCreatureTypes$ True | Description$ Text.\nOracle:Text.";
const GROVE: &str = "Name:Test Silver Grove\nManaCost:no cost\nTypes:Land Cave\n\
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const GULL: &str = "Name:Test Ice Gull\nManaCost:1 U\nTypes:Creature Bird\nPT:1/2\nOracle:Text.";
const GLEN: &str = "Name:Test Hollow Tree\nManaCost:no cost\nTypes:Land Creature Forest Treefolk\nPT:1/3\nOracle:Text.";
const REMOVE: &str = "Name:Test Empty Sky\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn game() -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LENS, GROVE, GULL, GLEN, REMOVE], &[]),
        1706,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(A, Hand, &["Test Silver Lens", "Test Empty Sky"]);
    let grove = sc.card(A, Battlefield, "Test Silver Grove");
    let gull = sc.card(B, Battlefield, "Test Ice Gull");
    let tree = sc.card(A, Battlefield, "Test Hollow Tree");
    let mut s = Script::new(sc.build());
    s.cast("Test Silver Lens").pay().pass_all();
    (s, grove, gull, tree)
}

fn prism() -> CounterKind {
    CounterKind::Named(CounterName::new("prism").unwrap())
}

fn mana(s: &Script, id: ObjectId) -> Vec<M> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect()
}

#[test]
fn all_seventeen_subtypes_add_basic_mana_without_changing_supertype_or_printed_abilities() {
    let (mut s, grove, gull, _) = game();
    s.target_object(grove).target_object(gull).pass_all();
    let lens = s.find(A, Battlefield, "Test Silver Lens").unwrap();
    let text = rules_text(s.st.card_def(lens)).join(" ");
    assert!(text.contains("every land type in addition to"), "{text}");
    let c = chars(&s.st, grove);
    assert_eq!(c.land_types.len(), 5);
    assert_eq!(c.subtypes.len(), 12);
    assert!(!c.supertypes.contains(&Supertype::Basic));
    for t in LAND_TYPES {
        assert!(c.has_subtype(t), "{t}");
    }
    assert!(chars(&s.st, gull).has_subtype("Elf"));
    assert!(!chars(&s.st, gull).has_subtype("Gate"));
    let choices = mana(&s, grove);
    for m in [M::Colorless, M::White, M::Blue, M::Black, M::Green, M::Red] {
        assert!(choices.contains(&m), "{m:?}");
    }
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Empty Sky")
        .target_object(lens)
        .pay()
        .pass_all();
    for id in [grove, gull] {
        assert_eq!(s.st.object(id).counters_of(prism()), 1);
    }
    assert!(!chars(&s.st, gull).has_subtype("Elf"));
    assert_eq!(chars(&s.st, grove).subtypes, ["Cave"]);
    assert_eq!(mana(&s, grove), [M::Colorless]);
}

#[test]
fn cr_115_3_two_distinct_slots_can_choose_one_land_creature() {
    let (mut s, _, _, tree) = game();
    s.target_object(tree).target_object(tree).pass_all();
    assert_eq!(s.st.object(tree).counters_of(prism()), 2);
    assert!(s.events.iter().any(|event| matches!(event,
        engine_core::Event::CountersPut{object,kind,n:2} if *object==tree && *kind==prism())));
    let c = chars(&s.st, tree);
    assert!(c.has_subtype("Treefolk") && c.has_subtype("Gate") && c.has_subtype("Island"));
    assert!(!c.has_subtype("Elf"));
}

#[test]
fn omitting_the_land_does_not_redirect_its_counter_to_the_creature() {
    let (mut s, grove, gull, _) = game();
    s.respond(Response::Pick(vec![]))
        .target_object(gull)
        .pass_all();
    assert_eq!(s.st.object(gull).counters_of(prism()), 1);
    assert!(!chars(&s.st, grove).has_subtype("Island"));
}

#[test]
fn unsupported_subtypes_and_mixed_characteristic_definitions_stay_blocked() {
    assert!(forge_test_blockers(LENS).is_empty());
    for bad in [
        LENS.replace("AllNonBasicLandType", "UnknownLandType"),
        LENS.replace(
            "Affected$ Land.counters_GE1_PRISM",
            "CharacteristicDefining$ True | Affected$ Card.Self",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

// D-1542. A temporary additive type change captures a set at resolution.
const SEASON:&str="Name:Test Summer Dream
ManaCost:0
Types:Instant
A:SP$ Effect | StaticAbilities$ Bloom | RememberObjects$ Valid Land.YouCtrl | SubAbility$ Read | SpellDescription$ Text.
SVar:Bloom:Mode$ Continuous | Affected$ Permanent.IsRemembered | AddType$ AllBasicLandType | Description$ Text.
SVar:Read:DB$ Draw
Oracle:Text.";
#[test]
fn lands_at_resolution_gain_five_basic_types_and_keep_printed_abilities_until_cleanup() {
    assert!(
        forge_test_blockers(SEASON).is_empty(),
        "{:?}",
        forge_test_blockers(SEASON)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SEASON, GROVE, GLEN], &[]),
        1542,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let mine = sc.card(A, Battlefield, "Test Silver Grove");
    let tree = sc.card(A, Battlefield, "Test Hollow Tree");
    let theirs = sc.card(B, Battlefield, "Test Silver Grove");
    let spell = sc.card(A, Hand, "Test Summer Dream");
    let land = sc.card(A, Hand, "Island");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("every basic land type")
            && text.contains("until end of turn")
            && text.contains("Then draw a card"),
        "{text}"
    );
    s.cast("Test Summer Dream").pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert!(chars(&s.st, mine).has_subtype("Cave"));
    assert!(!chars(&s.st, mine).supertypes.contains(&Supertype::Basic));
    assert_eq!(chars(&s.st, tree).land_types.len(), 5);
    assert!(chars(&s.st, theirs).land_types.is_empty());
    let choices = mana(&s, mine);
    for m in [M::Colorless, M::White, M::Blue, M::Black, M::Red, M::Green] {
        assert!(choices.contains(&m), "{m:?}");
    }
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resumed] {
        g.pick("later land", |_, o| {
            *o == OptionDesc::PlayLand { card: land }
        });
        let later = g.find(A, Battlefield, "Island").unwrap();
        assert_eq!(chars(&g.st, later).land_types.len(), 1);
        assert_eq!(chars(&g.st, mine).land_types.len(), 5);
        for _ in 0..96 {
            if g.st.turn.active == B && g.st.turn.step == Step::Upkeep {
                break;
            }
            match g.kind() {
                engine_core::ChoiceKind::Priority => g.pass(),
                engine_core::ChoiceKind::DeclareAttackers
                | engine_core::ChoiceKind::DeclareBlockers => g.respond(Response::Pick(vec![])),
                other => panic!("{other:?}"),
            };
        }
        assert_eq!(g.st.turn.active, B);
        assert!(chars(&g.st, mine).land_types.is_empty());
        assert_eq!(chars(&g.st, tree).land_types.len(), 1);
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}
#[test]
fn modified_sets_durations_and_extra_type_changes_are_not_assumed() {
    for (from, to) in [
        ("Land.YouCtrl", "Land.OppCtrl"),
        ("Permanent.IsRemembered", "Permanent"),
        (
            "AllBasicLandType",
            "AllBasicLandType | RemoveAllAbilities$ True",
        ),
        ("SubAbility$ Read", "SubAbility$ Read | Duration$ Permanent"),
        ("SubAbility$ Read", "SubAbility$ Read | ValidTgts$ Land"),
    ] {
        let other = SEASON.replace(from, to);
        assert!(!forge_test_blockers(&other).is_empty(), "{other}");
    }
}

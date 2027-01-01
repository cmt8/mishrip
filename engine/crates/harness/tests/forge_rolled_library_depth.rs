//! D-2363. See docs/rules-notes/d2363-rolled-library-depth.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Echo Shaft";
const LAND: &str = "Name:Test Echo Shaft\nManaCost:no cost\nTypes:Land\n\
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\n\
A:AB$ Pump | Cost$ 5 T Exile<1/CARDNAME> | ValidTgts$ Artifact,Creature,Planeswalker | SorcerySpeed$ True | IsCurse$ True | SubAbility$ Roll | SpellDescription$ Text.\n\
SVar:Roll:DB$ RollDice | Sides$ 10 | ResultSVar$ X | SubAbility$ Bury\n\
SVar:Bury:DB$ ChangeZone | Defined$ Targeted | Destination$ Library | LibraryPosition$ X\nOracle:Text.";
const GUIDE: &str = "Name:Test Echo Lens\nManaCost:1\nTypes:Artifact\n\
R:Event$ RollDice | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceEffect | VarName$ Number | VarValue$ ReplaceCount$Number/Plus.1 | SubAbility$ Less\n\
SVar:Less:DB$ ReplaceEffect | VarName$ Ignore | VarValue$ ReplaceCount$Ignore/Plus.1\nOracle:Text.";
const BIRD: &str = "Name:Test Echo Raven\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nOracle:";
const TAKE: &str = "Name:Test Echo Control\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Echo Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup(seed: u64, n: usize) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LAND, GUIDE, BIRD, TAKE, BREAK], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 8);
    sc.library(B, "Forest", n);
    sc.cards(A, Battlefield, &["Forest"; 5]);
    let source = sc.card(A, Battlefield, NAME);
    let bird = sc.card(B, Battlefield, "Test Echo Raven");
    (sc, source, bird)
}
#[test]
fn the_result_counts_cards_above_the_target_in_its_owners_library() {
    for (n, extra) in [(14, false), (1, false), (14, true), (0, true)] {
        let (mut sc, source, bird) = setup(2363, n);
        sc.card(A, Hand, "Test Echo Control");
        if extra {
            sc.card(A, Battlefield, "Test Echo Lens");
        }
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("Roll a d10") && words.contains("beneath"),
            "{words}"
        );
        s.cast("Test Echo Control").target_object(bird).pass_all();
        let before = s.st.zones.libraries[1].clone();
        s.activate(NAME);
        assert!(!s.options().contains(&OptionDesc::Target {
            target: Target::Object(source)
        }));
        s.target_object(bird).pay();
        assert!(s.find(A, Exile, NAME).is_some());
        assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            if g.kind() == ChoiceKind::IgnoreLowest {
                g.respond(Response::Pick(vec![0]));
            }
            let roll = g
                .events
                .iter()
                .find_map(|e| match e {
                    Event::DiceRolled {
                        player: A,
                        sides: 10,
                        natural,
                        ..
                    } if natural.len() == 1 => Some(natural[0] as usize),
                    _ => None,
                })
                .unwrap();
            assert_eq!(
                g.count(|e| matches!(e, Event::DieIgnored { .. })),
                usize::from(extra)
            );
            let mut expected = before.clone();
            let moved = g.find(B, Library, "Test Echo Raven").unwrap();
            expected.insert(n.saturating_sub(roll), moved);
            assert_eq!(g.st.zones.libraries[1], expected);
            assert_eq!(g.st.zones.libraries[0].len(), 8);
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn illegal_target_prevents_the_roll_after_the_land_is_exiled() {
    let (mut sc, _, bird) = setup(2364, 8);
    sc.card(A, Hand, "Test Echo Dust");
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .target_object(bird)
        .pay()
        .cast("Test Echo Dust")
        .target_object(bird)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    assert!(s.find(B, Graveyard, "Test Echo Raven").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
}
#[test]
fn sorcery_timing_restricts_the_roll_but_not_the_mana_ability() {
    let (mut sc, source, _) = setup(2365, 8);
    sc.turn(A, Step::BeginningOfCombat);
    let s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source)));
    assert!(s.has(|_, o| matches!(o,OptionDesc::TapForMana{source:id,..} if *id==source)));
}
#[test]
fn reject_unbound_depths_extra_targets_and_other_destinations() {
    for bad in [
        LAND.replace("LibraryPosition$ X", "LibraryPosition$ Y"),
        LAND.replace("Sides$ 10", "Sides$ 0"),
        LAND.replace("Defined$ Targeted", "Defined$ Self"),
        LAND.replace("Destination$ Library", "Destination$ Hand"),
        LAND.replace("SorcerySpeed$ True", "SorcerySpeed$ True | TargetMax$ 2"),
        LAND.replace("Oracle:Text.", "SVar:X:Count$Valid Creature\nOracle:Text."),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

//! D-1178. A mana value floor on this permission, not on a land play or another cast route.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SCOPE: &str = "Name:Test Glass Door\nManaCost:3\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Land.TopLibrary+YouCtrl,Card.TopLibrary+nonLand+YouCtrl | ValidAfterStack$ Spell.cmcGE4 | AffectedZone$ Library | MayPlay$ True | Description$ Text.\nOracle:You may look at the top card of your library any time.";
const CUBE: &str = "Name:Test Glass Cube\nManaCost:X X 1\nTypes:Artifact\nOracle:";
const LOW: &str =
    "Name:Test Glass Bead\nManaCost:3\nTypes:Creature Insect\nPT:1/1\nK:Morph:0\nOracle:Text.";
const HIGH: &str = "Name:Test Glass Star\nManaCost:4\nTypes:Artifact\nOracle:";
const MODAL: &str = "Name:Test Glass Lake\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Glass Fish\nManaCost:4\nTypes:Creature Fish\nPT:2/4\nOracle:";
const TAP: &str = "Name:Test Glass Frost\nManaCost:X\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const ODD: &str = "Name:Test Glass Gate\nManaCost:2\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Card.cmcEven | Caster$ Opponent | Description$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Glass Key\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Spell | Activator$ You | ValidCard$ Card.cmcGE5 | Amount$ 5\nOracle:Text.";
fn scene(lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCOPE, CUBE, LOW, HIGH, MODAL, TAP, ODD, CUT], &[]),
        1178,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Glass Door");
    for _ in 0..lands {
        sc.card(A, Battlefield, "Forest");
    }
    sc
}
fn offered(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ZoneCast { .. }))
}
fn top(s: &mut Script) -> &mut Script {
    s.pick("cast from the top", |_, o| {
        matches!(o, OptionDesc::ZoneCast { .. })
    })
}

#[test]
fn land_then_two_spells_from_the_top_and_a_hidden_card_below_the_minimum() {
    let mut sc = scene(7);
    sc.card(A, Library, "Test Glass Bead");
    sc.cards(A, Library, &["Test Glass Star", "Test Glass Star"]);
    let land = sc.card(A, Library, "Forest");
    let mut s = Script::new(sc.build());
    let text =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Glass Door").unwrap())).join(" ");
    assert!(text.contains("mana value 4 or greater"), "{text}");
    assert!(!offered(&s));
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: land });
    for _ in 0..2 {
        assert!(player_view(&s.st, B).players[0].library_top.is_none());
        assert!(player_view(&s.st, B).decision.is_none());
        top(&mut s);
        assert!(player_view(&s.st, A).players[0].library_top.is_none());
        s.pay().pass_all();
    }
    assert!(!offered(&s));
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Test Glass Star")
            .count(),
        2
    );
}
#[test]
fn evaluate_the_selected_face_and_keep_a_second_land_play_illegal() {
    let mut sc = scene(6);
    sc.cards(A, Library, &["Test Glass Lake", "Test Glass Lake"]);
    let mut s = Script::new(sc.build());
    assert!(s.has(|_, o| matches!(o, OptionDesc::ZoneCast { face: 1, .. })));
    s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    top(&mut s).pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Glass Fish").is_some());
    let mut sc = scene(6);
    sc.card(A, Library, "Test Glass Bead");
    let s = Script::new(sc.build());
    assert!(!s.can_cast("Test Glass Bead") && !offered(&s));
}
#[test]
fn require_an_affordable_x_on_this_route_counting_every_symbol() {
    for lands in [4, 7] {
        let mut sc = scene(lands);
        sc.card(A, Library, "Test Glass Cube");
        sc.card(A, Hand, "Test Glass Cube");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s), lands == 7);
        assert!(s.can_cast("Test Glass Cube"));
        if lands == 4 {
            s.cast("Test Glass Cube");
            assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
            continue;
        }
        top(&mut s);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 2, max: 3 });
        let mut loaded = load_json(&save_json(&s.st)).unwrap();
        let before = loaded.state_hash();
        assert!(engine_core::step(&mut loaded, Response::Number(1)).is_err());
        assert_eq!(before, loaded.state_hash());
        let mut replay = Script::new(loaded);
        for g in [&mut s, &mut replay] {
            g.x(2).pay().pass_all();
            assert!(g.find(A, Battlefield, "Test Glass Cube").is_some());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
    let mut sc = scene(0);
    sc.card(A, Battlefield, "Test Glass Key");
    sc.card(A, Library, "Test Glass Cube");
    let mut s = Script::new(sc.build());
    top(&mut s);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 2, max: 2 });
    s.x(2).pass_all();
    assert!(s.find(A, Battlefield, "Test Glass Cube").is_some());
}
#[test]
fn the_first_legal_odd_x_needs_enough_targets_even_before_payment() {
    for n in [4, 5] {
        let mut sc = scene(6);
        sc.card(A, Library, "Test Glass Frost");
        sc.card(B, Battlefield, "Test Glass Gate");
        for _ in 0..n {
            sc.card(B, Battlefield, "Test Glass Bead");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s), n == 5);
        if n == 5 {
            top(&mut s);
            assert_eq!(s.options(), [OptionDesc::AnnounceX { value: 5 }]);
        }
    }
}
#[test]
fn exact_proposed_spell_and_visibility_are_required() {
    assert!(forge_test_blockers(SCOPE).is_empty());
    for bad in [
        SCOPE.replace("Spell.cmcGE4", "Spell.cmcGT4"),
        SCOPE.replace("Spell.cmcGE4", "Spell.cmcGEX"),
        SCOPE.replace("Spell.cmcGE4", "Spell.cmcGE4+Red"),
        SCOPE.replace("MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 1"),
        SCOPE
            .lines()
            .filter(|l| !l.contains("MayLookAt"))
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

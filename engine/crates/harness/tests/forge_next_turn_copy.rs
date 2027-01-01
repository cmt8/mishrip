//! D-2604. See docs/rules-notes/d2604-next-turn-copy.md.
use card_model::{CardType, CounterKind, Keyword, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, PlayerId, Response,
    actions::{GameAction, execute},
    copy,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Glass Sparrow";
const MIMIC:&str="Name:Test Glass Sparrow
ManaCost:3
Types:Legendary Creature Human Scout Bird
PT:2/2
T:Mode$ Phase | Phase$ Main1 | ValidPlayer$ You | Execute$ Alter | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Alter:DB$ Clone | ValidTgts$ Creature | TgtZone$ Battlefield,Graveyard | TargetMin$ 0 | TargetMax$ 1 | Duration$ UntilYourNextTurn | NewName$ Test Glass Sparrow | AddTypes$ Legendary & Creature & Human & Scout & Bird | RemoveCardTypes$ True | RemoveSubTypes$ True
Oracle:At the beginning of your first main phase, until your next turn, become a copy of up to one target creature on the battlefield or creature card in a graveyard, keeping this name and types.";
const ELK: &str = "Name:Test Glass Elk\nManaCost:1\nTypes:Snow Artifact Creature Elk\nPT:4/5\nK:Vigilance\nOracle:Vigilance";
const FOX: &str =
    "Name:Test Glass Fox\nManaCost:2\nTypes:Creature Fox\nPT:3/1\nK:Reach\nOracle:Reach";
const OWL: &str =
    "Name:Test Glass Owl\nManaCost:3\nTypes:Creature Owl\nPT:1/3\nK:Flying\nOracle:Flying";
const KILL: &str = "Name:Test Glass Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const LOSS: &str = "Name:Test Glass Debt\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 1\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[MIMIC, ELK, FOX, OWL, KILL, LOSS, EXTRA, SKIP, TAKE], &[]),
        2604,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::Draw);
    sc
}
#[test]
fn take_the_models_copiable_values_and_preserve_status_and_exceptions() {
    for zone in [Battlefield, Graveyard] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        let model = sc.card(B, zone, "Test Glass Elk");
        if zone == Battlefield {
            sc.counters(model, CounterKind::PlusOne, 3);
        }
        sc.tapped(source);
        sc.counters(source, CounterKind::PlusOne, 1);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("until your next turn")
                && text.contains("up to one target creature")
                && text.contains("legendary Human Scout Bird creature"),
            "{text}"
        );
        s.pass_all().target_object(model).pass_all();
        let c = chars(&s.st, source);
        assert_eq!(c.name, NAME);
        assert!(c.has(Keyword::Vigilance));
        assert_eq!(c.card_types, [CardType::Creature]);
        assert!(
            c.supertypes.contains(&Supertype::Legendary) && c.supertypes.contains(&Supertype::Snow)
        );
        assert_eq!(c.subtypes, ["Human", "Scout", "Bird"]);
        assert_eq!((c.power, c.toughness), (Some(5), Some(6)));
        assert!(s.st.object(source).tapped);
        assert!(s.st.stack.is_empty());
    }
}
const EXTRA: &str = "Name:Test Windfall Day\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 3 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const SKIP: &str = "Name:Test Still Day\nManaCost:1\nTypes:Enchantment\nR:Event$ BeginTurn | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ExtraTurn$ True | Skip$ True | Description$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Glass Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn advance(s: &mut Script, p: PlayerId) {
    let turn = s.st.turn.turn_number;
    for _ in 0..36 {
        if s.st.turn.turn_number != turn {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers => s.respond(Response::Pick(vec![])),
            other => panic!("unexpected {other:?}"),
        };
    }
    assert_ne!(s.st.turn.turn_number, turn);
    assert_eq!(s.st.turn.active, p);
}

fn timed(st: &mut GameState, id: ObjectId, model: ObjectId, controller: PlayerId) {
    let values = copy::values(st, model);
    execute(
        st,
        GameAction::BecomeCopyUntilTurn {
            object: id,
            origin: None,
            values,
            controller,
        },
    );
}
fn ordinary(st: &mut GameState, id: ObjectId, model: ObjectId, until_end_of_turn: bool) {
    let values = copy::values(st, model);
    execute(
        st,
        GameAction::BecomeCopy {
            object: id,
            origin: None,
            values,
            until_end_of_turn,
        },
    );
}
fn begin(st: &mut GameState, player: PlayerId) {
    execute(st, GameAction::EndUntilYourTurn { of: vec![player] });
}

#[test]
fn optional_target_includes_self_and_rechecks_zone_identity() {
    for action in ["self", "none", "destroy"] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        let model = sc.card(B, Battlefield, "Test Glass Fox");
        sc.card(A, Hand, "Test Glass Crack");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.options().len(), 2);
        match action {
            "self" => s.target_object(source),
            "none" => s.respond(Response::Pick(vec![])),
            _ => s
                .target_object(model)
                .cast("Test Glass Crack")
                .target_object(model)
                .pass_all(),
        }
        .pass_all();
        assert_eq!(s.st.object(source).copy.is_some(), action == "self");
        assert_eq!(
            s.count(|e| matches!(e, engine_core::Event::Fizzled { .. })),
            usize::from(action == "destroy")
        );
        assert_eq!(chars(&s.st, source).power, Some(2));
    }
}

#[test]
fn a_skipped_extra_turn_and_changed_controller_keep_the_original_deadline() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    let model = sc.card(C, Graveyard, "Test Glass Fox");
    sc.card(B, Battlefield, "Test Still Day");
    sc.card(B, Hand, "Test Glass Theft");
    sc.card(A, Hand, "Test Windfall Day");
    let mut s = Script::new(sc.build());
    s.pass_all().target_object(model).pass_all();
    s.cast("Test Windfall Day").target_player(A).pass_all();
    s.pass()
        .cast("Test Glass Theft")
        .target_object(source)
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        advance(g, B);
        let c = chars(&g.st, source);
        assert_eq!(c.controller, B);
        assert!(c.has(Keyword::Reach));
        advance(g, C);
        assert!(chars(&g.st, source).has(Keyword::Reach));
        advance(g, A);
        let c = chars(&g.st, source);
        assert!(!c.has(Keyword::Reach));
        assert_eq!((c.controller, c.power), (B, Some(2)));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn expire_at_a_departed_players_missing_turn_including_phased_objects() {
    for phased in [true, false] {
        let mut sc = scene();
        sc.turn(A, Step::PostcombatMain);
        sc.life(B, 1);
        let source = sc.card(C, Battlefield, "Test Glass Owl");
        let model = sc.card(A, Battlefield, "Test Glass Elk");
        sc.card(A, Hand, "Test Glass Debt");
        timed(&mut sc.st, source, model, B);
        if phased {
            execute(
                &mut sc.st,
                GameAction::PhaseOut {
                    objects: vec![source],
                },
            );
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Glass Debt").target_player(B).pass_all();
        assert!(!s.st.in_game(B));
        assert!(s.st.object(source).copy.is_some());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            advance(g, C);
            assert!(g.st.object(source).copy.is_none());
            assert!(chars(&g.st, source).has(Keyword::Flying));
        }
    }
}

#[test]
fn nested_turn_copies_restore_only_the_layers_whose_deadlines_have_not_passed() {
    for reverse in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        let fox = sc.card(A, Battlefield, "Test Glass Fox");
        let elk = sc.card(A, Battlefield, "Test Glass Elk");
        let owl = sc.card(A, Battlefield, "Test Glass Owl");
        let mut st = sc.build();
        ordinary(&mut st, source, fox, false);
        timed(&mut st, source, elk, A);
        timed(&mut st, source, owl, B);
        let mut st = load_json(&save_json(&st)).unwrap();
        begin(&mut st, if reverse { B } else { A });
        assert!(chars(&st, source).has(if reverse {
            Keyword::Vigilance
        } else {
            Keyword::Flying
        }));
        begin(&mut st, if reverse { A } else { B });
        assert!(chars(&st, source).has(Keyword::Reach));
        st.check_invariants().unwrap();
    }
}

#[test]
fn cleanup_layers_stack_on_either_side_of_a_next_turn_copy_and_an_indefinite_copy_supersedes_both()
{
    for permanent in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        let fox = sc.card(A, Battlefield, "Test Glass Fox");
        let elk = sc.card(A, Battlefield, "Test Glass Elk");
        let owl = sc.card(A, Battlefield, "Test Glass Owl");
        let mut st = sc.build();
        ordinary(&mut st, source, fox, true);
        timed(&mut st, source, elk, A);
        assert!(!st.temporary_copies.contains_key(&source));
        ordinary(&mut st, source, owl, true);
        assert!(chars(&st, source).has(Keyword::Flying));
        let mut st = load_json(&save_json(&st)).unwrap();
        if permanent {
            ordinary(&mut st, source, fox, false);
        }
        execute(&mut st, GameAction::ExpireEndOfTurn);
        assert!(chars(&st, source).has(if permanent {
            Keyword::Reach
        } else {
            Keyword::Vigilance
        }));
        begin(&mut st, A);
        assert_eq!(
            chars(&st, source).power,
            Some(if permanent { 3 } else { 2 })
        );
        st.check_invariants().unwrap();
    }
}

#[test]
fn mutation_after_a_copy_still_supplies_abilities_when_the_previous_layer_resumes() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Glass Fox");
    let elk = sc.card(A, Battlefield, "Test Glass Elk");
    let model = sc.card(A, Battlefield, "Test Glass Fox");
    let owl = sc.card(A, Stack, "Test Glass Owl");
    let mut st = sc.build();
    ordinary(&mut st, source, elk, false);
    timed(&mut st, source, model, A);
    execute(
        &mut st,
        GameAction::Mutate {
            object: source,
            spell: owl,
            above: false,
        },
    );
    let c = chars(&st, source);
    assert!(c.has(Keyword::Reach) && c.has(Keyword::Flying));
    let mut st = load_json(&save_json(&st)).unwrap();
    begin(&mut st, A);
    let c = chars(&st, source);
    assert!(c.has(Keyword::Vigilance) && c.has(Keyword::Flying) && !c.has(Keyword::Reach));
    st.check_invariants().unwrap();
}

#[test]
fn mismatched_shapes_target_limits_and_durations_stay_blocked() {
    for (from, to) in [
        ("Main1", "Main2"),
        ("Battlefield,Graveyard", "Battlefield,Hand"),
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("NewName$ Test Glass Sparrow", "NewName$ Test Glass Finch"),
        ("RemoveSubTypes$ True", "RemoveSubTypes$ False"),
        ("Legendary & Creature & Human", "Legendary & Creature & Fox"),
        (
            "Duration$ UntilYourNextTurn",
            "Duration$ UntilEndOfYourNextTurn",
        ),
        (
            "RemoveCardTypes$ True",
            "RemoveCardTypes$ True | GainThisAbility$ True",
        ),
    ] {
        assert!(
            !forge_test_blockers(&MIMIC.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

//! D-1882. CR 305.2, 400.7, 601.3e, 701.17.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Heap Lantern";
const BIRD: &str = "Test Heap Finch";
const PERMIT: &str = "Name:Test Heap Lantern\nManaCost:0\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Land.YouOwn+ThisTurnEnteredFrom_Library,Permanent.YouOwn+ThisTurnEnteredFrom_Library | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\nOracle:Text.";
const FINCH: &str =
    "Name:Test Heap Finch\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:Flash\nOracle:Flash";
const MILL: &str = "Name:Test Heap Wind\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 3 | Defined$ Player | SpellDescription$ Text.\nOracle:Text.";
const SORT: &str = "Name:Test Heap Sort\nManaCost:0\nTypes:Instant\nA:SP$ Surveil | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Heap Rain\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PERMIT, FINCH, MILL, SORT, KILL], &[]),
        1882,
    );
    sc.turn(active, step);
    for p in [A, B] {
        sc.library(p, "Island", 9);
        sc.cards(p, Library, &["Forest", "Test Heap Rain", BIRD]);
    }
    sc.cards(A, Graveyard, &[BIRD, "Forest"]);
    sc.cards(
        A,
        Hand,
        &[NAME, "Test Heap Wind", "Test Heap Sort", "Test Heap Rain"],
    );
    sc
}
fn offers(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::GraveyardPlay {
                card,
                kind: CardType::Land,
                ..
            }
            | OptionDesc::ZoneCast { card, .. } => Some(*card),
            _ => None,
        })
        .collect()
}
fn mill(s: &mut Script) {
    s.cast("Test Heap Wind").pass_all();
    while s.kind() == ChoiceKind::OrderGraveyard {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
}
#[test]
fn a_land_play_and_a_cast_share_one_allowance_per_source() {
    let mut sc = scene(A, Step::PrecombatMain);
    let lamp = sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(lamp)).join(" ");
    assert!(
        text.contains("During each of your turns, you may play a land or cast a permanent spell")
            && text.contains("only once per turn")
            && text.contains("from your library this turn"),
        "{text}"
    );
    assert!(offers(&s).is_empty());
    mill(&mut s);
    let choices = offers(&s);
    assert_eq!(choices.len(), 2);
    for id in choices {
        assert!(s.st.object(id).arrived.milled && s.st.object(id).owner == A);
        assert!(matches!(s.name(id).as_str(), "Forest" | BIRD));
    }
    let saved = save_json(&s.st);
    for land_first in [true, false] {
        let mut g = Script::new(load_json(&saved).unwrap());
        if land_first {
            g.pick("land", |_, o| {
                matches!(
                    o,
                    OptionDesc::GraveyardPlay {
                        kind: CardType::Land,
                        ..
                    }
                )
            });
        } else {
            g.pick("spell", |_, o| matches!(o, OptionDesc::ZoneCast { .. }))
                .pass_all();
        }
        assert!(offers(&g).is_empty());
        if !land_first {
            g.cast("Test Heap Rain").target(BIRD).pass_all();
        }
        g.cast(NAME).pass_all();
        let remaining = offers(&g);
        assert_eq!(remaining.len(), 1);
        assert_eq!(
            g.name(remaining[0]),
            if land_first { BIRD } else { "Forest" }
        );
    }
}
#[test]
fn surveil_also_qualifies_but_a_prior_turn_or_an_opponents_turn_does_not() {
    for active in [A, B] {
        let mut sc = scene(active, Step::PostcombatMain);
        sc.card(A, Battlefield, NAME);
        let mut s = Script::new(sc.build());
        if active == B {
            s.pass();
        }
        s.cast("Test Heap Sort")
            .pass_all()
            .respond(Response::Pick(vec![0]));
        if active == B {
            s.pass();
        }
        let cards = offers(&s);
        assert_eq!(cards.len(), usize::from(active == A));
        if let [one] = cards.as_slice() {
            assert!(!s.st.object(*one).arrived.milled);
        }
        for _ in 0..70 {
            if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain {
                break;
            }
            if matches!(
                s.kind(),
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers
            ) {
                s.respond(Response::Pick(vec![]));
            } else {
                s.pass();
            }
        }
        assert_eq!(s.st.turn.step, Step::PrecombatMain);
        assert!(offers(&s).is_empty());
    }
}
#[test]
fn outside_main_phases_only_a_spell_with_permission_to_be_cast_now_qualifies() {
    let mut sc = scene(A, Step::End);
    sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    mill(&mut s);
    let options = offers(&s);
    assert_eq!(options.len(), 1);
    assert_eq!(s.name(options[0]), BIRD);
    for bad in [
        PERMIT.replace("Permanent.YouOwn", "Card.YouOwn"),
        PERMIT.replace("From_Library", "From_Hand"),
        PERMIT.replace("PlayerTurn", "OpponentTurn"),
        PERMIT.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

//! D-2382. CR 107.3f, 118.12, 608.2g and 903.4.
use card_model::{Color, color_identity, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Prism Knight";
const KNIGHT: &str = "Name:Test Prism Knight\nManaCost:3\nTypes:Creature Knight\nPT:2/2\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Read | TriggerDescription$ Text.\n\
 SVar:Read:AB$ Draw | Cost$ X W U B | NumCards$ X\nSVar:X:Count$xPaid\nOracle:Text.";
const WATCH: &str = "Name:Test Prism Bell\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | Execute$ Create | TriggerDescription$ Text.\n\
 SVar:Create:AB$ Token | Cost$ PayLife<4> | TokenAmount$ Y | TokenScript$ test_prism_fish | TokenOwner$ You\n\
 SVar:Y:Count$YouDrewThisTurn\nOracle:Text.";
const FISH: (&str, &str) = (
    "test_prism_fish",
    "Name:Test Prism Fish\nManaCost:no cost\nTypes:Creature Fish\nColors:blue\nPT:1/1\nOracle:",
);
const RESEARCH: &str = "Name:Test Prism Research\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn attack(black: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[KNIGHT, WATCH, RESEARCH], &[FISH]),
        2382,
    );
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, NAME);
    sc.cards(
        A,
        Battlefield,
        &[
            "Plains",
            "Island",
            if black { "Swamp" } else { "Forest" },
            "Forest",
            "Forest",
            "Test Prism Bell",
        ],
    );
    sc.card(A, Hand, "Test Prism Research");
    for player in [A, B] {
        sc.library(player, "Forest", 8);
    }
    let mut s = Script::new(sc.build());
    let def = s.st.card_def(attacker);
    let text = rules_text(def).join(" ");
    assert!(
        text.contains("pay {X}{W}{U}{B}") && text.contains("draw X cards"),
        "{text}"
    );
    assert_eq!(
        color_identity(def),
        [Color::White, Color::Blue, Color::Black]
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    s
}

#[test]
fn pay_on_resolution_then_count_actual_draws_at_the_end_step() {
    let mut s = attack(true);
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    assert!(s.decision().validate(&Response::Number(3)).is_err());
    assert!(player_view(&s.st, B).decision.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.x(2).pay();
        assert_eq!(g.st.player(A).drawn_this_turn, 2);
        for _ in 0..20 {
            if g.st.turn.step == Step::End {
                break;
            }
            match g.kind() {
                ChoiceKind::DeclareBlockers => {
                    g.respond(Response::Pick(vec![]));
                }
                ChoiceKind::Priority => {
                    g.pass_all();
                }
                k => panic!("{k:?}"),
            }
        }
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack.len(), 1);
        g.cast("Test Prism Research")
            .pay()
            .pass_all()
            .pass_all()
            .pick("life", |_, o| *o == OptionDesc::Accept);
        assert_eq!(g.st.player(A).life, 16);
        assert_eq!(g.st.player(A).drawn_this_turn, 3);
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.st.object(id).is_token)
                .count(),
            3
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn zero_draws_still_require_every_colored_symbol() {
    let mut s = attack(true);
    s.pick("pay", |_, o| *o == OptionDesc::Accept).x(0).pay();
    for name in ["Plains", "Island", "Swamp"] {
        assert!(s.st.object(s.find(A, Battlefield, name).unwrap()).tapped);
    }
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    assert!(s.st.stack.is_empty());
}

#[test]
fn missing_color_removes_the_offer_and_declining_costs_nothing() {
    for black in [true, false] {
        let mut s = attack(black);
        if black {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(A).drawn_this_turn, 0);
        assert!(
            !s.st
                .object(s.find(A, Battlefield, "Plains").unwrap())
                .tapped
        );
    }
}

#[test]
fn reject_another_source_of_x_or_a_different_draw() {
    assert!(forge_test_blockers(KNIGHT).is_empty());
    for bad in [
        KNIGHT.replace("X W U B", "X X W"),
        KNIGHT.replace("X W U B", "X 2"),
        KNIGHT.replace("Count$xPaid", "Count$xPaid/Plus.1"),
        KNIGHT.replace("NumCards$ X", "NumCards$ 2"),
        KNIGHT.replace("NumCards$ X", "NumCards$ X | Defined$ Opponent"),
        KNIGHT.replace("NumCards$ X", "NumCards$ X | SubAbility$ Read"),
        KNIGHT.replace("Card.Self", "Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

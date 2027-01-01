//! D-1746. Public reveal, optional choice and random bottom.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const DESK:&str="Name:Test Evidence Desk
ManaCost:3
Types:Artifact
A:AB$ PeekAndReveal | Cost$ T Sac<X/Clue> | ValidTgts$ Opponent | PeekAmount$ X | NoPeek$ True | RememberRevealed$ True | SubAbility$ Pick | SpellDescription$ Text.
SVar:Pick:DB$ ChooseCard | Defined$ You | Amount$ 1 | Choices$ Permanent.nonLand+cmcLEX+IsRemembered | ChoiceZone$ Library | SubAbility$ Lift
SVar:Lift:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | GainControl$ True | Defined$ ChosenCard | SubAbility$ Bottom
SVar:Bottom:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered | Origin$ Library | Destination$ Library | LibraryPosition$ -1 | RandomOrder$ True | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True
SVar:X:Count$xPaid
Oracle:May bring a card to the battlefield under your control, the rest in a random order.";
const CLUE: &str = "Name:Test Hint\nManaCost:1\nTypes:Artifact Clue\nOracle:";
const HERO: &str = "Name:Test Brave\nManaCost:4\nTypes:Creature Soldier\nPT:1/2\nOracle:";
const LARGE: &str = "Name:Test Plume Giant\nManaCost:5\nTypes:Creature Giant\nPT:5/5\nOracle:";
const SPELL: &str = "Name:Test Clue Frost\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LAND: &str = "Name:Test Harbor Mill\nManaCost:no cost\nTypes:Artifact Land\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const AURA: &str = "Name:Test Shawl\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature.YouCtrl:creature you control\nOracle:Enchant creature you control";
fn scene(names: &[&str], cost: u32) -> (Scenario, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[DESK, CLUE, HERO, LARGE, SPELL, LAND, AURA], &[]),
        14,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 10);
    sc.library(C, "Island", 10);
    sc.card(A, Battlefield, "Test Evidence Desk");
    for _ in 0..cost {
        sc.card(A, Battlefield, "Test Hint");
    }
    let cards = sc.cards(B, Library, names);
    (sc, cards)
}
fn start(sc: Scenario, n: u32) -> Script {
    let mut s = Script::new(sc.build());
    s.activate("Test Evidence Desk");
    s.x(n).target_player(B).pay();
    if n > 0 {
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        s.respond(Response::Pick((0..n as usize).collect()))
            .keep_graveyard_order();
    }
    assert_eq!(s.st.stack[0].x, n);
    s.pass_all();
    s
}

#[test]
fn public_reveal_and_the_same_x_limit_choose_a_permanent_under_the_payers_control() {
    let (sc, ids) = scene(
        &[
            "Swamp",
            "Plains",
            "Test Brave",
            "Test Harbor Mill",
            "Test Clue Frost",
            "Test Plume Giant",
        ],
        4,
    );
    let s = start(sc, 4);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.who(), A);
    assert_eq!(s.options(), [OptionDesc::Card { card: ids[2] }]);
    for p in [A, B, C] {
        assert_eq!(player_view(&s.st, p).revealed.len(), 4);
    }
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    g.respond(Response::Pick(vec![0]));
    assert!(g.st.stack.is_empty());
    let taken = g.find(B, Battlefield, "Test Brave").unwrap();
    assert_eq!(controller_of(&g.st, taken), A);
    assert_eq!(g.st.object(taken).owner, B);
    for p in [A, B, C] {
        assert!(player_view(&g.st, p).revealed.is_empty());
    }
    let lib = &g.st.zones.libraries[B.index()];
    assert_eq!(lib.len(), 5);
    assert_eq!(&lib[3..], &ids[..2]);
    assert!(ids[3..].iter().all(|id| lib[..3].contains(id)));
    let source = g.find(A, Battlefield, "Test Evidence Desk").unwrap();
    let words = rules_text(g.st.card_def(source)).join(" ");
    assert!(
        words.contains("Target opponent reveals the top X cards")
            && words.contains("mana value X or less")
            && words.contains("under your control")
            && words.contains("random order"),
        "{words}"
    );
}
#[test]
fn zero_and_an_explicit_decline_are_both_legal() {
    let (sc, ids) = scene(&["Test Hint"], 1);
    let s = start(sc, 0);
    assert_eq!(s.st.zones.libraries[B.index()], ids);
    assert!(s.st.stack.is_empty());
    let (sc, ids) = scene(&["Test Hint", "Test Brave"], 4);
    let mut s = start(sc, 4);
    assert_eq!(s.options().len(), 2, "a short library does not reduce X");
    s.respond(Response::Pick(vec![]));
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.libraries[B.index()].len(), 2);
    assert!(
        ids.iter()
            .all(|id| s.st.zones.libraries[B.index()].contains(id))
    );
}

#[test]
fn an_aura_needs_a_legal_host_under_the_incoming_controller() {
    for yours in [true, false] {
        let (mut sc, ids) = scene(&["Forest", "Test Shawl"], 1);
        let creature = sc.card(if yours { A } else { B }, Battlefield, "Test Brave");
        let mut s = start(sc, 1);
        if yours {
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            assert_eq!(s.options(), [OptionDesc::Card { card: ids[1] }]);
            s.respond(Response::Pick(vec![0]));
            if s.kind() == ChoiceKind::AuraHost {
                assert_eq!(s.who(), A);
                assert_eq!(s.options(), [OptionDesc::Card { card: creature }]);
                s.respond(Response::Pick(vec![0]));
            }
            let aura = s.find(B, Battlefield, "Test Shawl").unwrap();
            assert_eq!(s.st.object(aura).attached_to, Some(creature));
            assert_eq!(controller_of(&s.st, aura), A);
        } else {
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.zones.libraries[B.index()], [ids[1], ids[0]]);
        }
    }
}
#[test]
fn reject_other_counts_visibility_and_remainder_shapes() {
    for bad in [
        DESK.replace("PeekAmount$ X", "PeekAmount$ 1"),
        DESK.replace("NoPeek$ True", "NoPeek$ False"),
        DESK.replace("cmcLEX", "cmcLTX"),
        DESK.replace("Amount$ 1", "Amount$ 2"),
        DESK.replace("GainControl$ True", "GainControl$ False"),
        DESK.replace("RandomOrder$ True", "RandomOrder$ False"),
        DESK.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        DESK.replace("Sac<X/Clue>", "Sac<1/Clue>"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

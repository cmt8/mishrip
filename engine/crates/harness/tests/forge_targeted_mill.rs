//! D-1050. Per-target mill counts and optional player groups. CR 608.2b,h.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const VAULT: &str = "Name:Test Vault\nManaCost:3\nTypes:Artifact\n\
A:AB$ Mill | Cost$ 0 | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ All | NumCards$ 1 | SpellDescription$ Text.\n\
A:AB$ Pump | Cost$ 0 | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ All | Exhaust$ True | SubAbility$ Players | SpellDescription$ Text.\n\
SVar:Players:DB$ RepeatEach | RepeatPlayers$ Targeted | RepeatSubAbility$ Erase\n\
SVar:Erase:DB$ Mill | Defined$ Remembered | NumCards$ Size\n\
SVar:Size:Count$ValidGraveyard Card.RememberedPlayerCtrl\nSVar:All:PlayerCountPlayers$Amount\nOracle:Exhaust — {0}: Mill.";
const HIDE: &str = "Name:Test Shelter\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";

fn choose(s: &mut Script, index: u16, players: &[PlayerId]) {
    s.pick(
        "mill",
        |_, o| matches!(o,OptionDesc::ActivateAbility{ability,..} if ability.index==index),
    );
    let picks = players
        .iter()
        .map(|p| {
            s.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Player(*p),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(picks));
}
fn settle(s: &mut Script) {
    s.pass_all();
    for _ in 0..3 {
        if s.kind() != ChoiceKind::OrderGraveyard {
            break;
        }
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
fn game() -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[VAULT, HIDE], &[]),
        1050,
    );
    sc.turn(A, Step::PrecombatMain);
    for (p, n) in [(A, 0), (B, 2), (C, 5)] {
        sc.library(p, "Forest", 4);
        for _ in 0..n {
            sc.card(p, Graveyard, "Island");
        }
    }
    sc.card(B, Hand, "Test Shelter");
    sc.card(A, Battlefield, "Test Vault");
    Script::new(sc.build())
}
fn libraries(s: &Script) -> [usize; 3] {
    [A, B, C].map(|p| s.st.zones.list(Library, p).len())
}
#[test]
fn use_each_targets_own_graveyard_at_resolution_and_as_many_cards_as_possible() {
    let mut s = game();
    let id = s.find(A, Battlefield, "Test Vault").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Exhaust —")
            && text.contains("any number of target players")
            && text.contains("graveyard"),
        "{text}"
    );
    choose(&mut s, 1, &[B, A, C]);
    // Change one target's count while the exhaust activation waits.
    choose(&mut s, 0, &[B]);
    settle(&mut s);
    assert_eq!(libraries(&s), [4, 3, 4]);
    s.st = load_json(&save_json(&s.st)).unwrap();
    settle(&mut s);
    assert_eq!(libraries(&s), [4, 0, 0]);
    assert_eq!(
        [A, B, C].map(|p| s.st.zones.list(Graveyard, p).len()),
        [0, 6, 9]
    );
}
#[test]
fn only_the_remaining_legal_players_mill_and_even_no_targets_spends_exhaust() {
    for (seats, hide, left) in [
        (vec![], false, [4, 4, 4]),
        (vec![B], true, [4, 4, 4]),
        (vec![B, C], true, [4, 4, 0]),
        (vec![B], false, [4, 2, 4]),
    ] {
        let mut s = game();
        choose(&mut s, 1, &seats);
        if hide {
            s.pass().cast("Test Shelter").pass_all();
        }
        settle(&mut s);
        assert_eq!(libraries(&s), left);
        assert!(
            !s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{ability,..} if ability.index==1))
        );
        choose(&mut s, 0, &[A]);
        settle(&mut s);
        assert_eq!(libraries(&s)[0], 3);
    }
}
#[test]
fn reject_other_repeat_subjects_filter_counts_and_side_instructions() {
    for bad in [
        VAULT.replace("RepeatPlayers$ Targeted", "RepeatPlayers$ Opponent"),
        VAULT.replace("RememberedPlayerCtrl", "YouCtrl"),
        VAULT.replace("Defined$ Remembered", "Defined$ You"),
        VAULT.replace("PlayerCountPlayers", "PlayerCountOpponents"),
        VAULT.replace("TargetMin$ 0", "TargetMin$ 1"),
        VAULT.replace("NumCards$ Size", "NumCards$ Size | RememberMilled$ True"),
        VAULT.replace("Exhaust$ True", "Exhaust$ True | NumAtt$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

//! D-330. Invented cards. See docs/rules-notes/d330-other-player.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Name:Test Amber Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/2\nOracle:";
const TOLL: &str = "Name:Test Amber Toll\nManaCost:0\nTypes:Instant\n\
    A:SP$ Sacrifice | Defined$ Player.Other | SacValid$ Creature | SpellDescription$ Text.\nOracle:Each other player sacrifices a creature.";
const PRICE: &str = "Name:Test Amber Price\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ Discard | Defined$ Player.Other | Mode$ TgtChoose | NumCards$ 1 | RememberDiscarded$ True | SubAbility$ Benefit | SpellDescription$ Text.\n\
    SVar:Benefit:DB$ Draw | NumCards$ X | SubAbility$ End\nSVar:X:Remembered$Amount\n\
    SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Each other player discards a card. Draw a card for each card discarded this way.";
const PURGE: &str = "Name:Test Amber Purge\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | AITgtOwnCards$ True | SpellDescription$ Text.\nOracle:Exile target creature card from a graveyard.";

fn scene(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[FOX, extra], &[]),
        330,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc
}

#[test]
fn on_someone_elses_turn_other_means_other_than_the_controller() {
    let mut sc = scene(TOLL);
    sc.card(B, Zone::Hand, "Test Amber Toll");
    for p in [A, B, C] {
        sc.cards(p, Zone::Battlefield, &["Test Amber Fox", "Test Amber Fox"]);
    }
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Amber Toll").pass_all();
    for p in [A, C] {
        assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, p));
        s.pick("fox", |_, o| matches!(o, OptionDesc::Card { .. }));
    }
    assert!(s.find(A, Zone::Graveyard, "Test Amber Fox").is_some());
    assert!(s.find(B, Zone::Graveyard, "Test Amber Fox").is_none());
    assert!(s.find(C, Zone::Graveyard, "Test Amber Fox").is_some());
}

#[test]
fn followup_counts_only_cards_discarded_by_the_other_players() {
    for other in [false, true] {
        let mut sc = scene(PRICE);
        sc.card(A, Zone::Hand, "Test Amber Price");
        sc.card(A, Zone::Hand, "Test Amber Fox");
        sc.cards(B, Zone::Hand, &["Test Amber Fox", "Test Amber Fox"]);
        if other {
            sc.card(C, Zone::Hand, "Test Amber Fox");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Amber Price").pass_all();
        while s.kind() == ChoiceKind::Discard {
            assert_ne!(s.who(), A);
            s.pick("discard", |_, o| matches!(o, OptionDesc::Card { .. }));
        }
        assert_eq!(s.st.zones.hands[A.index()].len(), 2 + usize::from(other));
        assert!(s.find(A, Zone::Hand, "Test Amber Fox").is_some());
    }
}

#[test]
fn ai_preferences_leave_graveyard_choices_unchanged() {
    for hint in ["", " | AITgtOwnCards$ True"] {
        for own in [true, false] {
            let mut script = PURGE.replace(" | AITgtOwnCards$ True", hint);
            if own {
                script = script.replace("ValidTgts$ Creature", "ValidTgts$ Creature.YouOwn");
            }
            let mut sc = scene(&script);
            sc.card(A, Zone::Hand, "Test Amber Purge");
            let mine = sc.card(A, Zone::Graveyard, "Test Amber Fox");
            let theirs = sc.card(C, Zone::Graveyard, "Test Amber Fox");
            sc.card(B, Zone::Graveyard, "Forest");
            let mut s = Script::new(sc.build());
            s.cast("Test Amber Purge");
            assert_eq!(s.options().len(), if own { 1 } else { 2 });
            s.target_object(if own { mine } else { theirs }).pass_all();
            assert!(
                s.find(if own { A } else { C }, Zone::Exile, "Test Amber Fox")
                    .is_some()
            );
        }
    }
    assert!(!forge_test_blockers(&PURGE.replace("AITgtOwnCards", "OtherUnknownRule")).is_empty());
    assert!(!forge_test_blockers(&TOLL.replace("Player.Other", "Player.Other+Unknown")).is_empty());
}

//! D-2127. Resolution choice for all creatures with odd or even mana values.
use card_model::Keyword;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CLAIM: &str = "Name:Test Uneven Charge\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChooseEvenOdd | StackDescription$ SpellDescription | SubAbility$ Clear | SpellDescription$ Text.\n\
SVar:Clear:DB$ DestroyAll | ValidCards$ Creature.cmcChosenEvenOdd | SubAbility$ Take\n\
SVar:Take:DB$ GainControl | AllValid$ Creature | Untap$ True | AddKWs$ Haste | LoseControl$ EOT\nOracle:Choose odd or even.";
const EXILE: &str = "Name:Test Uneven Light\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChooseEvenOdd | StackDescription$ SpellDescription | SubAbility$ Clear | SpellDescription$ Text.\n\
SVar:Clear:DB$ ChangeZoneAll | ChangeType$ Creature.cmcChosenEvenOdd | Origin$ Battlefield | Destination$ Exile\nOracle:Choose odd or even.";
const EVEN: &str =
    "Name:Test Cloud\nManaCost:0\nTypes:Creature Spirit\nPT:1/1\nK:Shroud\nOracle:Shroud";
const ODD: &str = "Name:Test Mist\nManaCost:1\nTypes:Creature Spirit\nPT:1/1\nOracle:";
const KEEP: &str = "Name:Test Hill\nManaCost:3\nTypes:Artifact Creature Golem\nPT:3/3\nK:Indestructible\nOracle:Indestructible";
const ROCK: &str = "Name:Test Spire\nManaCost:1\nTypes:Artifact\nOracle:";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CLAIM, EXILE, EVEN, ODD, KEEP, ROCK], &[]),
        2127,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.cards(A, Hand, &["Test Uneven Charge", "Test Uneven Light"]);
    sc
}
fn choose(s: &mut Script, odd: bool) {
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    assert_eq!(s.options().len(), 2);
    s.pick("parity",|_,o|matches!(o,OptionDesc::Instruction{text,..} if text.contains(if odd{"odd"}else{"even"})));
}
#[test]
fn cr_608_2d_choose_only_on_resolution_then_control_all_survivors() {
    for odd in [false, true] {
        let mut sc = setup();
        let blocked = sc.card(B, Battlefield, "Test Hill");
        let zero = sc.card(B, Battlefield, "Test Cloud");
        let one = sc.card(B, Battlefield, "Test Mist");
        let mine = sc.card(A, Battlefield, "Test Mist");
        let other = sc.card(B, Battlefield, "Test Spire");
        for id in [blocked, zero, one, mine, other] {
            sc.tapped(id);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Uneven Charge");
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            choose(g, odd);
            for (id, removed) in [(zero, !odd), (one, odd), (mine, odd), (blocked, false)] {
                assert_eq!(g.st.objects.contains_key(&id), !removed);
                if !removed {
                    assert_eq!(chars(&g.st, id).controller, A);
                    assert!(chars(&g.st, id).has(Keyword::Haste));
                    assert!(!g.st.object(id).tapped);
                }
            }
            assert_eq!(chars(&g.st, other).controller, B);
            assert!(g.st.object(other).tapped);
            for _ in 0..18 {
                if g.st.turn.active == B {
                    break;
                }
                g.pass();
            }
            assert_eq!(chars(&g.st, blocked).controller, B);
            assert!(!chars(&g.st, blocked).has(Keyword::Haste));
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn exile_ignores_indestructible_and_both_choices_are_legal_with_no_matching_cards() {
    for odd in [true, false] {
        let mut sc = setup();
        sc.card(B, Battlefield, "Test Hill");
        let mut s = Script::new(sc.build());
        s.cast("Test Uneven Light").pass_all();
        choose(&mut s, odd);
        assert_eq!(s.find(B, Exile, "Test Hill").is_some(), odd);
        assert_eq!(s.find(B, Battlefield, "Test Hill").is_none(), odd);
    }
}
#[test]
fn unrelated_followups_and_other_parity_subjects_are_blocked() {
    for bad in [
        CLAIM.replace("cmcChosenEvenOdd", "cmcOther"),
        CLAIM.replace("EOT", "Permanent"),
        EXILE.replace("Origin$ Battlefield", "Origin$ Graveyard"),
        EXILE.replace("Creature.cmc", "Card.cmc"),
        EXILE.replace("SP$ ChooseEvenOdd", "SP$ ChooseEvenOdd | Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

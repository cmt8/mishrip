//! D-1731. See docs/rules-notes/d1731-library-count.md.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Paper Funnel";
const DEVICE: &str = "Name:Test Paper Funnel
ManaCost:4
Types:Artifact
A:AB$ Dig | Cost$ T | ValidTgts$ Player | DestinationZone$ Exile | DigNum$ Pages | ChangeNum$ All
SVar:Pages:Count$ValidLibrary Card.TargetedPlayerOwn/Minus.2
Oracle:Text.";
const DRAW: &str = "Name:Test Margin Note\nManaCost:0\nTypes:Instant\nA:SP$ Draw | ValidTgts$ Player | NumCards$ 1\nOracle:Text.";
const LOSS: &str = "Name:Test End Call\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 50\nOracle:Text.";
fn setup(device: &str, count: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[device, DRAW, LOSS], &[]),
        1731,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Island", 12);
    sc.library(B, "Plains", count);
    sc.library(C, "Swamp", 6);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Margin Note", "Test End Call"]);
    Script::new(sc.build())
}
#[test]
fn a_size_adjusted_by_a_fixed_amount_preserves_the_bottom_in_order() {
    for n in [0, 1, 2, 4, 6] {
        for keep in [0, 1, 2] {
            let suffix = if keep == 0 {
                String::new()
            } else {
                format!("/Minus.{keep}")
            };
            let mut s = setup(&DEVICE.replace("/Minus.2", &suffix), n);
            let words = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
            if keep == 1 {
                assert!(
                    words.contains("bottom card of target player's library"),
                    "{words}"
                );
            }
            let before = s.st.zones.libraries[B.index()].clone();
            s.activate(NAME).target_player(B).pay().pass_all();
            assert_eq!(s.st.zones.libraries[B.index()], before[..n.min(keep)]);
            assert_eq!(s.st.zones.exile.len(), n.saturating_sub(keep));
            assert!(
                s.st.zones
                    .exile
                    .iter()
                    .all(|&id| s.st.object(id).owner == B && s.st.object(id).face_down.is_none())
            );
            assert_eq!(s.st.zones.libraries[A.index()].len(), 12);
            assert_eq!(s.st.zones.libraries[C.index()].len(), 6);
        }
    }
}
#[test]
fn only_the_still_legal_target_is_counted_at_resolution() {
    for lose in [true, false] {
        let mut s = setup(DEVICE, 6);
        s.activate(NAME).target_player(B).pay();
        s.cast(if lose {
            "Test End Call"
        } else {
            "Test Margin Note"
        })
        .target_player(B)
        .pay()
        .pass_all();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.st.zones.exile.len(), if lose { 0 } else { 3 });
            assert_eq!(g.st.zones.libraries[C.index()].len(), 6);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn reject_unbound_owners_extra_filters_and_unknown_arithmetic() {
    for bad in [
        DEVICE.replace("ValidTgts$ Player", "Defined$ You"),
        DEVICE.replace("Player |", "Player | TargetMax$ 2 |"),
        DEVICE.replace("Card.TargetedPlayerOwn", "Land.TargetedPlayerOwn"),
        DEVICE.replace("/Minus.2", "/Minus.Bad"),
        DEVICE.replace("/Minus.2", "/Minus.2/Plus.4"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

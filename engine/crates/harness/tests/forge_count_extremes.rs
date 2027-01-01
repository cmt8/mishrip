//! D-1823. A variable floor or ceiling compares two independent counts.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ELF: &str = "Name:Test Pond Elf\nManaCost:2\nTypes:Creature Elf\nPT:1/2\nOracle:Text.";
const GUIDE:&str="Name:Test Moss Guide
ManaCost:0
Types:Creature Elf Wizard
PT:3/3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Read | TriggerDescription$ Text.
SVar:Read:DB$ Draw | Defined$ You | NumCards$ N
SVar:N:Count$Valid Elf.YouCtrl/LimitMin.Old
SVar:Old:Count$ValidGraveyard Elf.YouOwn
Oracle:When this creature enters, draw cards equal to the number of Elves you control or the number of Elf cards in your graveyard, whichever is greater.";
const KILL: &str = "Name:Test Dry Pond\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Destroy target creature.";
const STONE: &str = "Name:Test Ivy Stone
ManaCost:1
Types:Creature Construct
PT:1/1
S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | Description$ Text.
SVar:X:Count$Valid Land.YouCtrl/LimitMin.N
SVar:N:Count$ValidGraveyard Land.YouOwn
Oracle:Text.";

fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, ELF, KILL], &[]),
        1823,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn cr_109_2_use_both_control_and_ownership_for_each_independent_count() {
    for greatest in [false, true] {
        let def = if greatest {
            GUIDE.into()
        } else {
            GUIDE
                .replace("LimitMin", "LimitMax")
                .replace("greater", "less")
        };
        for (field, grave) in [(1, 0), (2, 4), (3, 3), (3, 1)] {
            let mut sc = scene(&def);
            let id = sc.card(A, Hand, "Test Moss Guide");
            for _ in 1..field {
                sc.card(A, Battlefield, "Test Pond Elf");
            }
            for _ in 0..grave {
                sc.card(A, Graveyard, "Test Pond Elf");
            }
            for zone in [Graveyard, Battlefield] {
                sc.card(B, zone, "Test Pond Elf");
                sc.card(A, zone, "Forest");
            }
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
            assert!(
                text.contains(if greatest {
                    "whichever is greater"
                } else {
                    "whichever is less"
                }) && text.contains("graveyard"),
                "{text}"
            );
            s.cast("Test Moss Guide").pass_all().pass_all();
            assert_eq!(
                s.st.player(A).drawn_this_turn,
                if greatest {
                    field.max(grave)
                } else {
                    field.min(grave)
                }
            );
        }
    }
}
#[test]
fn cr_608_2h_use_updated_counts_even_if_the_source_changes_zones() {
    let mut sc = scene(GUIDE);
    sc.card(A, Hand, "Test Moss Guide");
    sc.cards(A, Graveyard, &["Test Pond Elf", "Test Pond Elf"]);
    sc.card(B, Hand, "Test Dry Pond");
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Guide")
        .pass_all()
        .pass()
        .cast("Test Dry Pond")
        .target("Test Moss Guide")
        .pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.player(A).drawn_this_turn, 3);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cr_611_3a_layered_pair_recomputes_on_each_change() {
    for (op, before, after) in [("LimitMin", 2, 3), ("LimitMax", 2, 2)] {
        let mut sc = scene(&STONE.replace("LimitMin", op));
        let id = sc.card(A, Battlefield, "Test Ivy Stone");
        sc.card(A, Battlefield, "Forest");
        sc.card(A, Graveyard, "Forest");
        sc.card(A, Hand, "Forest");
        let mut s = Script::new(sc.build());
        assert_eq!(chars(&s.st, id).power, Some(before));
        s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
        assert_eq!(chars(&s.st, id).power, Some(after));
    }
}
#[test]
fn reject_cycles_noncounts_and_unsupported_zones() {
    for rhs in [
        "Count$Valid Land.YouCtrl/LimitMin.X",
        "Count$Valid Land.YouCtrl/Plus.1",
        "Count$YourLifeTotal",
        "Count$ValidHand Card.YouOwn",
        "Count$Valid Creature.powerGE3",
        "Count$Valid Creature.Unknown",
    ] {
        let text = STONE.replace("Count$ValidGraveyard Land.YouOwn", rhs);
        assert!(!forge_test_blockers(&text).is_empty(), "{rhs}");
    }
}

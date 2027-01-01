//! D-2818. CR 118.12, 508.3a, 603.2, 603.4, 603.6a, 603.10, 613.4 and 702.19a.
//! See docs/rules-notes/d2818-equal-pt.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LENS:&str="Name:Test Balance Lens
ManaCost:2
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.equalPT+YouCtrl | TriggerZones$ Battlefield | Execute$ Study | TriggerDescription$ Text.
SVar:Study:AB$ Draw | Cost$ 1
Oracle:Text.";
const OX:&str="Name:Test Balance Ox
ManaCost:3
Types:Creature Ox
PT:3/3
T:Mode$ Attacks | ValidCard$ Creature.equalPT+YouCtrl | TriggerZones$ Battlefield | Execute$ Grant | TriggerDescription$ Text.
SVar:Grant:DB$ Pump | Defined$ TriggeredAttackerLKICopy | KW$ Trample
Oracle:Text.";
const GROW: &str = "Name:Test Balance Strength\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 1 | NumDef$ 0 | SpellDescription$ Text.\nOracle:Text.";
const BOOST: &str = "Name:Test Balance Ward\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddToughness$ 1 | Description$ Text.\nOracle:Text.";
const FOX: &str = "Test Balance Fox";
const CAT: &str = "Test Balance Cat";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                LENS,
                OX,
                GROW,
                BOOST,
                "Name:Test Balance Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nK:Flash\nOracle:Flash",
                "Name:Test Balance Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/1\nK:Flash\nOracle:Flash",
                "Name:Test Balance Cup\nManaCost:0\nTypes:Artifact\nOracle:",
                "Name:Test Balance Ghost\nManaCost:0\nTypes:Creature Spirit\nPT:0/0\nOracle:",
            ],
            &[],
        ),
        2818,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc
}
#[test]
fn the_trigger_uses_layered_stats_and_controller_after_entry() {
    for (name, seat, boost, expect) in [
        (FOX, A, false, true),
        (CAT, A, false, false),
        (FOX, A, true, false),
        (CAT, A, true, true),
        (FOX, B, false, false),
        ("Test Balance Cup", A, false, false),
        ("Test Balance Ghost", A, false, true),
    ] {
        let mut sc = board();
        let lens = sc.card(A, Battlefield, "Test Balance Lens");
        if boost {
            sc.card(A, Battlefield, "Test Balance Ward");
        }
        sc.card(seat, Hand, name);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(lens)).join(" ").to_lowercase();
        assert!(
            text.contains("power equal to its toughness")
                && text.contains("pay {1}")
                && text.contains("draw a card"),
            "{text}"
        );
        if seat == B {
            s.pass();
        }
        s.cast(name).pass_all();
        assert_eq!(
            s.st.stack.len(),
            usize::from(expect),
            "{seat:?} {name} boost={boost}"
        );
    }
}
#[test]
fn a_later_change_cannot_erase_the_trigger_and_only_payment_draws() {
    for pay in [false, true] {
        let mut sc = board();
        sc.card(A, Battlefield, "Test Balance Lens");
        let land = sc.card(A, Battlefield, "Forest");
        sc.cards(A, Hand, &[FOX, "Test Balance Strength"]);
        let mut s = Script::new(sc.build());
        s.cast(FOX).pass_all();
        s.cast("Test Balance Strength")
            .target(FOX)
            .pass_all()
            .pass_all();
        assert_eq!(s.who(), A);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            if pay {
                g.pick("pay", |_, o| {
                    matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
                })
                .pay();
            } else {
                g.pick("decline", |_, o| *o == OptionDesc::Decline);
            }
            assert_eq!(g.st.object(land).tapped, pay);
            assert_eq!(g.st.zones.list(Hand, A).len(), usize::from(pay));
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn only_the_attackers_that_match_at_declaration_gain_trample() {
    let mut sc = board();
    let ox = sc.card(A, Battlefield, "Test Balance Ox");
    let cat = sc.card(A, Battlefield, CAT);
    sc.card(A, Hand, "Test Balance Strength");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    for attacker in [ox, cat] {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].subject, Some(ox));
    s.cast("Test Balance Strength")
        .target_object(ox)
        .pass_all()
        .pass_all();
    assert!(chars(&s.st, ox).has(Keyword::Trample));
    assert!(!chars(&s.st, cat).has(Keyword::Trample));
}
#[test]
fn restrictions_keep_the_test_on_creatures_and_out_of_continuous_selectors() {
    for good in [LENS, BOOST, OX] {
        assert!(forge_test_blockers(good).is_empty(), "{good}");
    }
    for bad in [
   LENS.replace("Creature.equalPT","Artifact.equalPT"),
   LENS.replace("equalPT","equalBasePT"),
   LENS.replace("equalPT","equalPT+powerLTtoughness"),
   BOOST.replace("Creature.YouCtrl","Creature.YouCtrl+equalPT"),
   "Name:Test Balance Return\nManaCost:1\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.equalPT+YouOwn | SpellDescription$ Text.\nOracle:Text.".to_owned(),
 ]{assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");}
}

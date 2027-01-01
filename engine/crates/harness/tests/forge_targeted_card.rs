//! D-1068. A mode can refer to its sole permanent target again.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Primitive, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RIVER: &str = "Name:Test Willow River\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Charm | MinCharmNum$ 1 | CharmNum$ Count$Compare Y GE1.2.1 | Choices$ Mill,Bless | AdditionalDescription$ If you control a commander as you cast this spell, you may choose both instead.\n\
SVar:Mill:DB$ Mill | NumCards$ 2 | ValidTgts$ Player | SubAbility$ Recover | SpellDescription$ Text.\n\
SVar:Recover:DB$ ChangeZoneAll | ChangeType$ Land.YouCtrl | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True\n\
SVar:Bless:DB$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ X | SubAbility$ Grant | SpellDescription$ Text.\n\
SVar:Grant:DB$ Pump | Defined$ TargetedCard | KW$ Trample\n\
SVar:X:Count$Valid Land.YouCtrl\nSVar:Y:Count$Valid Card.IsCommander+YouCtrl\n\
Oracle:Choose one. If you control a commander as you cast this spell, you may choose both instead.\\n• Target player mills two cards. Return all land cards from your graveyard to the battlefield tapped.\\n• Put X +1/+1 counters on target creature, where X is the number of lands you control. It gains trample until end of turn.";
const FOX: &str = "Name:Test Willow Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nOracle:Text.";
const LORD: &str =
    "Name:Test Willow Lord\nManaCost:1\nTypes:Legendary Creature Fox\nPT:2/1\nOracle:Text.";
const KILL: &str = "Name:Test Lost Fox\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RIVER, FOX, LORD, KILL], &[]),
        1068,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Hand, "Test Willow River");
    sc.card(A, Battlefield, "Island");
    sc.card(A, Graveyard, "Mountain");
    sc
}
#[test]
fn the_second_mode_sees_the_lands_that_the_first_mode_returned() {
    for answer in [false, true] {
        let mut sc = board();
        sc.commander(A, Battlefield, "Test Willow Lord");
        let fox = sc.card(B, Battlefield, "Test Willow Fox");
        sc.card(B, Hand, "Test Lost Fox");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Willow River").unwrap()))
            .join(" ")
            .to_lowercase();
        assert!(
            text.contains("trample") && text.contains("target creature"),
            "{text}"
        );
        s.cast("Test Willow River")
            .respond(Response::Pick(vec![0, 1]))
            .target_player(A)
            .target_object(fox);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        if answer {
            s.pass().cast("Test Lost Fox").target_object(fox).pass_all();
        }
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all().keep_graveyard_order();
        assert_eq!(s.st.zones.list(Library, A).len(), 8);
        for land in ["Forest", "Mountain"] {
            assert!(s.st.object(s.find(A, Battlefield, land).unwrap()).tapped);
        }
        if answer {
            assert!(s.find(B, Graveyard, "Test Willow Fox").is_some());
        } else {
            assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 4);
            assert!(chars(&s.st, fox).has(Keyword::Trample));
            s.pass_all().pass_all();
            assert!(!chars(&s.st, fox).has(Keyword::Trample));
            assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 4);
        }
    }
}
#[test]
fn a_single_mode_needs_no_player_target() {
    let mut sc = board();
    let fox = sc.card(A, Battlefield, "Test Willow Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Willow River");
    assert!(matches!(
        s.decision().prim,
        Primitive::PickN { min: 1, max: 1 }
    ));
    s.mode(1).target_object(fox).pass_all();
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 1);
    assert!(chars(&s.st, fox).has(Keyword::Trample));
    assert!(s.find(A, Graveyard, "Mountain").is_some());
}
#[test]
fn reject_ambiguous_chain_targets_or_new_targets_on_the_grant() {
    for bad in [
        RIVER.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        RIVER.replace("KW$ Trample", "KW$ Trample | ValidTgts$ Creature"),
        RIVER
            .replace("KW$ Trample", "KW$ Trample | SubAbility$ Again")
            .replace(
                "Oracle:",
                "SVar:Again:DB$ Tap | ValidTgts$ Creature\nOracle:",
            ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

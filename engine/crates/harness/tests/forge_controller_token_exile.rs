//! D-2170. See docs/rules-notes/d2170-same-name-tokens.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Ash Sweep\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Pump | ValidTgts$ Permanent.nonLand+OppCtrl | SubAbility$ Move | SpellDescription$ Text.\n\
SVar:Move:DB$ ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ TargetedCard.Self,Card.NotDefinedTargeted+token+sharesNameWith Targeted+ControlledBy TargetedController\nOracle:Text.";
const FOX: &str = "Name:Test Ash Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const CAT: &str = "Name:Test Ash Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nOracle:";
const COPY: &str = "Name:Test Ash Twin\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const VEIL: &str = "Name:Test Ash Coat\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, FOX, CAT, COPY, VEIL], &[]),
        2170,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Ash Sweep");
    sc.card(B, Hand, "Test Ash Coat");
    sc.cards(B, Hand, &["Test Ash Twin"; 3]);
    sc
}
#[test]
fn cr_201_2_a_token_or_nontoken_target_keeps_the_same_peer_filter() {
    for token in [false, true] {
        let mut sc = scene();
        let first = sc.card(B, Battlefield, "Test Ash Fox");
        let other = sc.card(B, Battlefield, "Test Ash Fox");
        let cat = sc.card(B, Battlefield, "Test Ash Cat");
        let land = sc.card(B, Battlefield, "Forest");
        sc.card(A, Hand, "Test Ash Twin");
        let mut s = Script::new(sc.build());
        let spell = s.find(A, Hand, "Test Ash Sweep").unwrap();
        let words = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            words.contains("target nonland permanent an opponent controls")
                && words.contains("tokens that player controls"),
            "{words}"
        );
        s.cast("Test Ash Twin").target_object(first).pass_all();
        let mine = *s.st.zones.battlefield.last().unwrap();
        let mut copies = vec![];
        for model in [first, first, cat] {
            s.pass()
                .cast("Test Ash Twin")
                .target_object(model)
                .pass_all();
            copies.push(*s.st.zones.battlefield.last().unwrap());
        }
        let target = if token { copies[0] } else { first };
        s.cast("Test Ash Sweep");
        for id in [mine, land] {
            assert!(!s.has(|_,o|matches!(o,OptionDesc::Target{target:Target::Object(object)} if *object == id)));
        }
        s.target_object(target)
            .pass()
            .cast("Test Ash Coat")
            .target_object(copies[1])
            .pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            for id in [first, other, cat, mine, copies[0], copies[1], copies[2]] {
                let exiled = id == target || id == copies[0] || id == copies[1];
                assert_eq!(
                    g.count(|e| matches!(e,Event::ZoneChange{old,to:Exile,..}if *old==id)),
                    usize::from(exiled)
                );
                assert_eq!(g.st.zones.battlefield.contains(&id), !exiled);
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_608_2b_an_illegal_target_spares_its_tokens() {
    let mut sc = scene();
    let first = sc.card(B, Battlefield, "Test Ash Fox");
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Ash Twin")
        .target_object(first)
        .pass_all();
    let copy = *s.st.zones.battlefield.last().unwrap();
    s.cast("Test Ash Sweep")
        .target_object(first)
        .pass()
        .cast("Test Ash Coat")
        .target_object(first)
        .pass_all()
        .pass_all();
    for id in [first, copy] {
        assert!(s.st.zones.battlefield.contains(&id));
    }
}
#[test]
fn unproven_group_filters_remain_blocked() {
    for bad in [
        SPELL.replace("+token", ""),
        SPELL.replace("ControlledBy TargetedController", "ControlledBy You"),
        SPELL.replace("+OppCtrl", ""),
        SPELL.replace("Destination$ Exile", "Destination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

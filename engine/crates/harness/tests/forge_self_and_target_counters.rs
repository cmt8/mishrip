//! D-1640. See docs/rules-notes/d1640-self-and-target-counters.md.
use card_model::{CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Glass Knight";
const KNIGHT: &str = "Name:Test Glass Knight\nManaCost:W\nTypes:Creature Knight\nPT:2/3\n\
 K:etbCounter:Indestructible:1\n\
 A:AB$ Pump | Cost$ 1 SubCounter<1/Indestructible> | ValidTgts$ Creature.Other | KW$ Indestructible | CounterNum$ 1 | SubAbility$ Share | SpellDescription$ Text.\n\
 SVar:Share:DB$ PutCounter | CounterTypes$ Lifelink,P1P1 | Defined$ Self & Targeted | CounterNum$ 1\nOracle:Text.";
const PAIR: &str = "Name:Test Glass Knight\nManaCost:W\nTypes:Creature Knight\nPT:2/3\n\
 A:AB$ PutCounter | Cost$ T | ValidTgts$ Creature | Defined$ Self & Targeted | CounterType$ P1P1 | SpellDescription$ Text.\nOracle:Text.";
const HARE: &str = "Name:Test Pale Hare\nManaCost:2\nTypes:Creature Rabbit\nPT:1/2\nOracle:";
const BOUNCE: &str = "Name:Test Blue Cloud\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BONUS: &str = "Name:Test Glass Bell\nManaCost:2\nTypes:Artifact\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | EffectOnly$ True | ValidCounterType$ P1P1 | ReplaceWith$ Plus | Description$ Text.\n\
 SVar:Plus:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Plus.1\nOracle:Text.";

fn scene(card: &str, bonus: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, HARE, BOUNCE, BONUS], &[]),
        1640,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Plains", 8);
    }
    let knight = sc.card(A, Battlefield, NAME);
    let hare = sc.card(B, Battlefield, "Test Pale Hare");
    sc.card(B, Hand, "Test Blue Cloud");
    if card == KNIGHT {
        sc.counters(knight, C::of_keyword(Keyword::Indestructible).unwrap(), 1);
        sc.card(A, Battlefield, "Plains");
    }
    if bonus {
        sc.card(A, Battlefield, "Test Glass Bell");
    }
    (Script::new(sc.build()), knight, hare)
}

fn check(s: &Script, id: ObjectId, live: bool, indestructible: bool) {
    let c = chars(&s.st, id);
    assert_eq!(c.has(Keyword::Indestructible), indestructible);
    assert_eq!(c.has(Keyword::Lifelink), live);
    for kind in [C::PlusOne, C::of_keyword(Keyword::Lifelink).unwrap()] {
        assert_eq!(s.st.object(id).counters_of(kind), u32::from(live));
    }
}

#[test]
fn a_temporary_bonus_then_two_kinds_on_both_creatures() {
    let (mut s, knight, hare) = scene(KNIGHT, false);
    let text = rules_text(s.st.card_def(knight)).join(" ");
    assert!(
        text.contains("target creature has indestructible")
            && text.contains("lifelink counter and a +1/+1 counter")
            && text.contains("on that creature"),
        "{text}"
    );
    check(&s, knight, false, true);
    s.activate(NAME);
    assert_eq!(s.options().len(), 1);
    s.target_object(hare).pay();
    check(&s, knight, false, false);
    check(&s, hare, false, false);
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        check(g, knight, true, false);
        check(g, hare, true, true);
        for _ in 0..35 {
            if g.st.turn.active == B {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.st.turn.active, B);
        check(g, hare, true, false);
        check(g, knight, true, false);
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn losing_the_target_stops_resolution_but_losing_the_source_does_not() {
    for lose_source in [false, true] {
        let (mut s, knight, hare) = scene(KNIGHT, false);
        s.activate(NAME)
            .target_object(hare)
            .pay()
            .pass()
            .cast("Test Blue Cloud")
            .target_object(if lose_source { knight } else { hare })
            .pass_all()
            .pass_all();
        if lose_source {
            check(&s, hare, true, true);
        } else {
            check(&s, knight, false, false);
        }
    }
}

#[test]
fn one_source_that_is_also_the_target_gets_one_placement_with_both_counters() {
    for same in [true, false] {
        let (mut s, knight, hare) = scene(PAIR, true);
        s.activate(NAME);
        assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
        s.target_object(if same { knight } else { hare }).pass_all();
        assert_eq!(
            s.st.object(knight).counters_of(C::PlusOne),
            if same { 3 } else { 2 }
        );
        assert_eq!(s.st.object(hare).counters_of(C::PlusOne), u32::from(!same));
    }
}

#[test]
fn omitting_an_optional_target_preserves_the_source_placement() {
    let optional = PAIR.replace(
        "Creature | Defined",
        "Creature.Other | TargetMin$ 0 | TargetMax$ 1 | Defined",
    );
    let (mut s, knight, hare) = scene(&optional, false);
    let text = rules_text(s.st.card_def(knight)).join(" ");
    assert!(text.contains("up to one other target creature"), "{text}");
    s.activate(NAME).respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.st.object(knight).counters_of(C::PlusOne), 1);
    assert_eq!(s.st.object(hare).counters_of(C::PlusOne), 0);
}

#[test]
fn unsupported_pairs_and_unrelated_counter_amounts_stay_blocked() {
    for bad in [
        PAIR.replace("Creature | Defined", "Creature | TargetMax$ 2 | Defined"),
        PAIR.replace("Creature | Defined", "Player | Defined"),
        KNIGHT.replace("Lifelink,P1P1", "Flying,Flying"),
        KNIGHT.replace("Lifelink,P1P1", "Flying,Lifelink,P1P1"),
        KNIGHT.replace("CounterNum$ 1", "CounterNum$ 2"),
        KNIGHT.replace(" | SubAbility$ Share", ""),
        KNIGHT.replace("Self & Targeted", "Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

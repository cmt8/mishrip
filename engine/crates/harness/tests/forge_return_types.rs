//! D-971. CR 603.7c, 614.12. See docs/rules-notes/d971-return-types.md.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target, step,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const GATE: &str = "Test Dawn Gate";
const SPELL: &str = "Name:Test Dawn Gate\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature.YouCtrl,Planeswalker.YouCtrl | TargetMin$ 0 | TargetMax$ Limit | RememberChanged$ True | SubAbility$ Later | SpellDescription$ Text.\n\
 SVar:Limit:Count$Valid Permanent.YouCtrl\n\
 SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | RememberObjects$ RememberedLKI | Execute$ Policy | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Policy:DB$ Effect | ImprintOnHost$ True | ReplacementEffects$ AsEnters | RememberObjects$ DelayTriggerRememberedLKI | SubAbility$ Back | ForgetOnMoved$ Exile\n\
 SVar:AsEnters:Event$ Moved | Destination$ Battlefield | ReplacementResult$ Updated | ValidCard$ Creature.IsRemembered,Planeswalker.IsRemembered | ReplaceWith$ Stat | Description$ Text.\n\
 SVar:Stat:DB$ PutCounter | ETB$ True | CounterType$ P1P1 | CounterNum$ 1 | Defined$ ReplacedNewCard.Creature | SubAbility$ Power\n\
 SVar:Power:DB$ PutCounter | ETB$ True | CounterType$ LOYALTY | CounterNum$ 1 | Defined$ ReplacedNewCard.Planeswalker\n\
 SVar:Back:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Exile | Destination$ Battlefield | SubAbility$ Gone\n\
 SVar:Gone:DB$ ChangeZone | Defined$ Imprinted | Origin$ Command | Destination$ Exile | SubAbility$ Forget\n\
 SVar:Forget:DB$ Cleanup | ClearImprinted$ True\nOracle:Send any number of target creatures or planeswalkers you control away until the next end step.";
const CAT: &str = "Name:Test Dawn Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/2\nOracle:";
const SAGE: &str =
    "Name:Test Dawn Sage\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nOracle:";
const BOTH: &str = "Name:Test Dawn Giant\nManaCost:5\nTypes:Creature Planeswalker\nLoyalty:4\nPT:3/3\nK:etbCounter:P1P1:2\nOracle:";
const TAKE: &str = "Name:Test Dawn Shift\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Dawn Cure\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPELL, CAT, SAGE, BOTH, TAKE, REMOVE], &[]),
        971,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &[GATE, "Test Dawn Shift", "Test Dawn Cure"]);
    sc
}

fn choose(s: &mut Script, ids: &[ObjectId]) {
    s.cast(GATE);
    let choices = ids
        .iter()
        .map(|&id| {
            s.options()
                .iter()
                .position(|op| matches!(op,OptionDesc::Target{target:Target::Object(t)} if *t==id))
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(choices)).pay();
}

fn end(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
}

fn order(s: &mut Script) {
    for _ in 0..8 {
        if s.kind() != ChoiceKind::ChooseReplacement {
            return;
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.respond(Response::Pick(vec![0]));
    }
    panic!("replacements never finished");
}

#[test]
fn all_types_get_their_own_bonus_and_duplicate_targets_are_illegal() {
    let mut sc = scene();
    let cat = sc.card(A, Battlefield, "Test Dawn Cat");
    let sage = sc.card(A, Battlefield, "Test Dawn Sage");
    let both = sc.card(A, Battlefield, "Test Dawn Giant");
    for id in [sage, both] {
        sc.counters(id, K::LOYALTY, 6);
    }
    sc.counters(cat, K::PlusOne, 3);
    sc.card(B, Battlefield, "Test Dawn Cat");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    let spell = s.find(A, Hand, GATE).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("Exile any number")
            && text.contains("and/or")
            && text.contains("additional loyalty counter"),
        "{text}"
    );
    s.cast(GATE);
    assert_eq!(s.options().len(), 3);
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![0, 0])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    s.respond(Response::Pick(vec![0, 1, 2])).pay().pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects.len(), 3);
    assert_eq!(s.st.zones.exile.len(), 3);
    end(&mut s);
    order(&mut s);
    assert!(s.answered.iter().any(|d| {
        d.options
            .iter()
            .any(|o| matches!(o, OptionDesc::EntryBothCounters { .. }))
    }));
    for (name, plus, loyalty) in [
        ("Test Dawn Cat", 1, 0),
        ("Test Dawn Sage", 0, 4),
        ("Test Dawn Giant", 3, 5),
    ] {
        let id = s.find(A, Battlefield, name).unwrap();
        assert_eq!(s.st.object(id).counters_of(K::PlusOne), plus, "{name}");
        assert_eq!(s.st.object(id).counters_of(K::LOYALTY), loyalty, "{name}");
    }
    assert!(s.st.zones.exile.is_empty());
}

#[test]
fn partial_illegality_and_return_under_owner_control() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, "Test Dawn Cat");
    let b = sc.card(B, Battlefield, "Test Dawn Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Shift").target_object(b).pay().pass_all();
    choose(&mut s, &[a, b]);
    s.cast("Test Dawn Cure").target_object(a).pay().pass_all();
    s.pass_all();
    assert_eq!(s.st.delayed[0].objects.len(), 1);
    end(&mut s);
    let id = s.find(B, Battlefield, "Test Dawn Cat").unwrap();
    assert_eq!(s.st.object(id).controller, B);
    assert_eq!(s.st.object(id).counters_of(K::PlusOne), 1);
}

#[test]
fn empty_selection_resolves_but_all_illegal_targets_prevent_the_delay() {
    for empty in [true, false] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Dawn Cat");
        let mut s = Script::new(sc.build());
        if empty {
            choose(&mut s, &[]);
        } else {
            choose(&mut s, &[id]);
            s.cast("Test Dawn Cure").target_object(id).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.delayed.len(), usize::from(empty));
        if empty {
            end(&mut s);
        }
        assert!(s.st.zones.exile.is_empty());
    }
}

#[test]
fn reject_mismatched_return_scope_counters_and_limits() {
    for (old, new) in [
        (
            "Count$Valid Permanent.YouCtrl",
            "Count$Valid Creature.YouCtrl",
        ),
        ("ReplacedNewCard.Creature", "ReplacedNewCard"),
        ("CounterNum$ 1", "CounterNum$ 2"),
        ("LOYALTY", "CHARGE"),
        ("ETB$ True", "ETB$ False"),
        ("Origin$ Command", "Origin$ Battlefield"),
        ("ClearImprinted$ True", "ClearImprinted$ False"),
        (
            "Destination$ Battlefield | SubAbility$ Gone",
            "Destination$ Hand | SubAbility$ Gone",
        ),
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace(old, new)).is_empty(),
            "{old}"
        );
    }
}

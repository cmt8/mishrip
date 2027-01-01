//! D-2472. CR 107.1c, 122.1, 608.2d, 608.2f, 704.4.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SWEEP: &str = "Test Sweep";
const SPELL:&str="Name:Test Sweep
Types:Sorcery
ManaCost:0
A:SP$ RemoveCounter | CounterType$ Any | Choices$ Permanent | ChoiceOptional$ True | RememberAmount$ True | CounterNum$ Any | SubAbility$ Find | SpellDescription$ Text.
SVar:Find:DB$ Draw | NumCards$ N | Defined$ You | SubAbility$ Pay
SVar:Pay:DB$ LoseLife | LifeAmount$ N | Defined$ You | SubAbility$ Done
SVar:Done:DB$ Cleanup | ClearRemembered$ True
SVar:N:Count$RememberedNumber
Oracle:Remove any number of counters. Draw that many cards and lose that much life.";
const TOAD: &str = "Test Toad";
const GROW:&str="Name:Test Toad
Types:Creature Frog
ManaCost:0
PT:1/1
K:etbCounter:P1P1:2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | OptionalDecider$ You | Execute$ Gather | TriggerDescription$ Text.
SVar:Gather:DB$ RemoveCounter | Choices$ Creature.YouCtrl+counters_GE1_P1P1 | ChoiceOptional$ True | RememberAmount$ True | CounterType$ P1P1 | CounterNum$ Any | SubAbility$ Grow
SVar:Grow:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ N | Defined$ TriggeredCardLKICopy | SubAbility$ Done
SVar:Done:DB$ Cleanup | ClearRemembered$ True
SVar:N:Count$RememberedNumber/Twice
Oracle:This creature enters with two +1/+1 counters. When this creature enters, you may remove counters to add twice that many.";
const CRAB: &str =
    "Name:Test Quiet Crab\nTypes:Creature Crab\nManaCost:2\nPT:2/2\nK:Hexproof\nOracle:Hexproof";
const LOCK: &str = "Name:Test Lock\nTypes:Enchantment\nManaCost:3\nR:Event$ RemoveCounter | ValidCard$ Permanent.OppCtrl | ValidCounterType$ STUN | ActiveZones$ Battlefield | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Mirror\nTypes:Enchantment\nManaCost:5\nR:Event$ Draw | ActiveZones$ Battlefield | NotFirstCardInDrawStep$ True | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ Draw | Defined$ You | NumCards$ 2\nOracle:Text.";

fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[card, CRAB, LOCK, DOUBLE], &[]),
        2472,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 14);
    }
    sc.life(A, 20);
    sc
}
fn cast(mut sc: Scenario) -> Script {
    let id = sc.card(A, Hand, SWEEP);
    let text = rules_text(sc.st.card_def(id)).join(" ");
    assert!(
        text.contains("remove any number of counters")
            || text.contains("Remove any number of counters"),
        "{text}"
    );
    assert!(
        text.contains("the number of counters removed this way"),
        "{text}"
    );
    let mut s = Script::new(sc.build());
    s.cast(SWEEP).pass_all();
    s
}
fn share(id: ObjectId, k: C) -> OptionDesc {
    OptionDesc::CounterShare {
        from: Target::Object(id),
        kind: Some(k),
    }
}
fn allocation(s: &Script, pairs: &[(ObjectId, C, u32)]) -> Response {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::RemoveCounters, A));
    let Primitive::Allocate { total, .. } = s.decision().prim else {
        panic!()
    };
    let mut shares = vec![0; s.options().len()];
    let mut unused = total;
    for &(id, k, n) in pairs {
        let i = s.options().iter().position(|o| *o == share(id, k)).unwrap();
        shares[i] = n;
        unused -= n;
    }
    assert!(matches!(s.options().last(), Some(OptionDesc::UnusedShare)));
    *shares.last_mut().unwrap() = unused;
    Response::Allocate(shares)
}

#[test]
fn choose_mixed_kinds_on_both_sides_and_count_before_draw_replacements() {
    let mut sc = scene(SPELL);
    sc.card(A, Battlefield, "Test Mirror");
    sc.card(A, Battlefield, "Test Lock");
    let x = sc.card(A, Battlefield, "Forest");
    let y = sc.card(B, Battlefield, "Test Quiet Crab");
    let z = sc.card(B, Graveyard, "Test Quiet Crab");
    sc.counters(x, C::STUN, 3);
    sc.counters(y, C::PlusOne, 3);
    sc.counters(y, C::SHIELD, 1);
    sc.counters(y, C::STUN, 2);
    sc.counters(z, C::PlusOne, 1);
    let mut s = cast(sc);
    assert_eq!(s.options().len(), 4);
    assert!(!s.options().contains(&share(y, C::STUN)));
    assert!(!s.options().contains(&share(z, C::PlusOne)));
    let before = s.st.state_hash();
    let bad = allocation(&s, &[(y, C::SHIELD, 2)]);
    assert!(engine_core::step(&mut s.st, bad).is_err());
    assert_eq!(before, s.st.state_hash());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.respond(allocation(
            g,
            &[(x, C::STUN, 2), (y, C::PlusOne, 2), (y, C::SHIELD, 1)],
        ));
        assert_eq!(g.st.object(x).counters_of(C::STUN), 1);
        assert_eq!(g.st.object(y).counters_of(C::PlusOne), 1);
        assert_eq!(g.st.object(y).counters_of(C::STUN), 2);
        assert_eq!(g.st.object(y).counters_of(C::SHIELD), 0);
        assert_eq!(g.st.player(A).drawn_this_turn, 10);
        assert_eq!(g.st.player(A).life, 15);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn zero_with_or_without_available_counters_never_draws_or_costs_life() {
    for n in [0, 2] {
        let mut sc = scene(SPELL);
        let x = sc.card(A, Battlefield, "Forest");
        if n > 0 {
            sc.counters(x, C::STUN, n);
        }
        let mut s = cast(sc);
        if n > 0 {
            s.respond(allocation(&s, &[]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.object(x).counters_of(C::STUN), n);
        assert_eq!(s.st.player(A).drawn_this_turn, 0);
        assert_eq!(s.st.player(A).life, 20);
    }
}

#[test]
fn large_capacities_still_offer_every_pair_before_removal() {
    let mut sc = scene(SPELL);
    for p in [A, B] {
        let id = sc.card(p, Battlefield, "Forest");
        sc.counters(id, C::STUN, u32::MAX);
    }
    let mut s = cast(sc);
    for _ in 0..2 {
        assert!(matches!(
            s.decision().prim,
            Primitive::Allocate {
                total: u32::MAX,
                ..
            }
        ));
        s.respond(allocation(&s, &[]));
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).life, 20);
}

#[test]
fn a_specific_kind_includes_existing_counters_on_the_entering_source() {
    let mut sc = scene(GROW);
    let crab = sc.card(A, Battlefield, "Test Quiet Crab");
    let other = sc.card(B, Battlefield, "Test Quiet Crab");
    let land = sc.card(A, Battlefield, "Forest");
    for id in [crab, other, land] {
        sc.counters(id, C::PlusOne, 3);
    }
    sc.counters(crab, C::STUN, 1);
    sc.card(A, Hand, TOAD);
    let mut s = Script::new(sc.build());
    s.cast(TOAD).pass_all().pass_all();
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    let toad = s.find(A, Battlefield, TOAD).unwrap();
    assert_eq!(s.options().len(), 3);
    s.respond(allocation(
        &s,
        &[(toad, C::PlusOne, 1), (crab, C::PlusOne, 2)],
    ));
    assert_eq!(s.st.object(toad).counters_of(C::PlusOne), 7);
    assert_eq!(s.st.object(crab).counters_of(C::PlusOne), 1);
    assert_eq!(s.st.object(other).counters_of(C::PlusOne), 3);
    assert_eq!(s.st.object(land).counters_of(C::PlusOne), 3);
}

#[test]
fn block_changed_counters_results_and_unterminated_memory() {
    for bad in [
        SPELL.replace("ChoiceOptional$ True", "ChoiceOptional$ False"),
        SPELL.replace("LifeAmount$ N", "LifeAmount$ 2"),
        SPELL.replace("Defined$ You", "Defined$ Opponent"),
        SPELL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        GROW.replace("counters_GE1_P1P1", "counters_GE1_STUN"),
        GROW.replace("Number/Twice", "Number/Times.3"),
        GROW.replace("TriggeredCardLKICopy", "Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const CLEANER: &str = "Test Gardener";
const CREATURE:&str="Name:Test Gardener
Types:Creature Elf
ManaCost:0
PT:1/2
K:Flash
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Return | TriggerDescription$ Text.
SVar:Return:DB$ Pump | ValidTgts$ Creature.Other+YouCtrl | KW$ Persist
A:AB$ RemoveCounter | Cost$ W T | CounterNum$ Any | ValidTgts$ Creature.YouCtrl | CounterType$ Any | SorcerySpeed$ True | SpellDescription$ Text.
Oracle:Flash. When this creature enters, another target creature you control gains persist until end of turn. {W}, {T}: Remove any number of counters from target creature you control. Activate only as a sorcery.";
const KILL: &str = "Name:Test Fell\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";

fn gardener(step: Step) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CREATURE, CRAB, KILL], &[]),
        2472,
    );
    sc.turn(A, step);
    sc.card(A, Battlefield, "Plains");
    let id = sc.card(A, Battlefield, "Test Quiet Crab");
    sc.card(A, Hand, "Test Fell");
    (sc, id)
}

#[test]
fn any_number_on_one_target_uses_the_same_allocation_and_sorcery_restriction() {
    for step in [Step::PrecombatMain, Step::Upkeep] {
        let (mut sc, id) = gardener(step);
        let source = sc.card(A, Battlefield, CLEANER);
        sc.counters(id, C::STUN, 3);
        sc.counters(id, C::PlusOne, 2);
        let text = rules_text(sc.st.card_def(source)).join(" ");
        assert!(
            text.to_lowercase()
                .contains("remove any number of counters from target creature you control"),
            "{text}"
        );
        let mut s = Script::new(sc.build());
        if step == Step::Upkeep {
            assert!(
                !s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source))
            );
            continue;
        }
        s.activate(CLEANER).target_object(id).pay().pass_all();
        s.respond(allocation(&s, &[(id, C::STUN, 2), (id, C::PlusOne, 1)]));
        assert_eq!(s.st.object(id).counters_of(C::STUN), 1);
        assert_eq!(s.st.object(id).counters_of(C::PlusOne), 1);
    }
}

#[test]
fn lost_target_never_offers_removal_and_the_entry_trigger_grants_persist() {
    for grant in [false, true] {
        let (mut sc, id) = gardener(Step::PrecombatMain);
        sc.card(A, if grant { Hand } else { Battlefield }, CLEANER);
        sc.counters(id, C::STUN, 1);
        let mut s = Script::new(sc.build());
        if grant {
            s.cast(CLEANER).pass_all().target_object(id).pass_all();
        } else {
            s.activate(CLEANER).target_object(id).pay();
        }
        s.cast("Test Fell").target_object(id).pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        if grant {
            let new = s.find(A, Battlefield, "Test Quiet Crab").unwrap();
            assert_ne!(id, new);
            assert_eq!(s.st.object(new).counters_of(C::MinusOne), 1);
        } else {
            assert!(s.find(A, Graveyard, "Test Quiet Crab").is_some());
        }
    }
}

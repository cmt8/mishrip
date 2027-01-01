//! D-2257. CR 701.56. Choices are independent, changes simultaneous.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    mana::ManaType,
    testing::Scenario,
    turn::Step,
    zones::Zone::{self, *},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const JUMP: &str = "Name:Test Clock\nManaCost:2\nTypes:Artifact\nA:AB$ TimeTravel | Cost$ 0 | SorcerySpeed$ True | Amount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Step\nManaCost:0\nTypes:Sorcery\nA:SP$ TimeTravel | SubAbility$ More | SpellDescription$ Text.\nSVar:More:DB$ Draw\nOracle:Text.";
const MANA: &str = "Name:Test Cell\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | Amount$ Pool | SpellDescription$ Text.\nSVar:Pool:Count$CardCounters.Time\nOracle:Text.";
const GIFT: &str = "Name:Test Arrival\nManaCost:no cost\nTypes:Sorcery\nColors:green\nK:Suspend:2:G\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str =
    "Name:Test Timer\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nK:Shroud\nOracle:Shroud";
const LOCK: &str = "Name:Test Freeze\nManaCost:1\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidCard$ Creature | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Echo\nManaCost:0\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const WATCH: &str = "Name:Test Observer\nManaCost:1\nTypes:Artifact\nT:Mode$ CounterAddedAll | CounterType$ TIME | Valid$ Permanent.Other+YouCtrl | ValidSource$ You | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\nSVar:Heal:DB$ GainLife | LifeAmount$ 4\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[JUMP, DRAW, MANA, GIFT, FOX, LOCK, DOUBLE, WATCH], &[]),
        2257,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn timed(sc: &mut Scenario, p: PlayerId, zone: Zone, name: &str, count: u32) -> ObjectId {
    let id = sc.card(p, zone, name);
    sc.counters(id, C::TIME, count);
    id
}
fn change(object: ObjectId, add: bool) -> OptionDesc {
    OptionDesc::AdjustCounter {
        object,
        kind: C::TIME,
        add,
    }
}
fn adjust(s: &mut Script, id: ObjectId, add: bool) {
    assert_eq!(s.kind(), ChoiceKind::AdjustCounter);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options(), [change(id, false), change(id, true)]);
    s.pick("adjust time", |_, opt| *opt == change(id, add));
}
fn time(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(C::TIME)
}

#[test]
fn cr_701_56a_three_passes_recompute_the_pool_and_queue_a_last_counter_trigger() {
    let mut sc = scene();
    let clock = sc.card(A, Battlefield, "Test Clock");
    let mine = timed(&mut sc, A, Battlefield, "Test Timer", 2);
    let theirs = timed(&mut sc, B, Battlefield, "Test Timer", 1);
    let ordinary = timed(&mut sc, A, Exile, "Test Timer", 3);
    let suspended = timed(&mut sc, A, Exile, "Test Arrival", 1);
    let foreign = timed(&mut sc, B, Exile, "Test Arrival", 2);
    sc.card(A, Exile, "Test Arrival");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(clock)).join(" ");
    assert!(text.to_lowercase().contains("time travel"), "{text}");
    s.activate("Test Clock").pass_all();
    adjust(&mut s, mine, false);
    assert_eq!(time(&s, mine), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        adjust(s, suspended, false);
        assert_eq!((time(s, mine), time(s, suspended)), (1, 0));
        // The second and third passes have no suspended cards.
        // The cast trigger is waiting until this ability finishes.
        assert_eq!(s.st.stack.len(), 1);
        adjust(s, mine, true);
        assert_eq!(time(s, mine), 2);
        adjust(s, mine, false);
        assert_eq!(time(s, mine), 1);
        assert_eq!(
            (time(s, theirs), time(s, ordinary), time(s, foreign)),
            (1, 3, 2)
        );
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.who(), A);
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.st.object(suspended).zone, Exile);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn cr_608_2d_declining_an_adjustment_is_legal_when_only_removal_is_possible() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Freeze");
    let id = timed(&mut sc, A, Battlefield, "Test Timer", 1);
    sc.card(A, Battlefield, "Test Clock");
    let mut s = Script::new(sc.build());
    s.activate("Test Clock").pass_all();
    assert_eq!(s.options(), [change(id, false)]);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.options(), [change(id, false)]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(time(&s, id), 0);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}

#[test]
fn cr_614_one_replaced_batch_one_trigger_and_a_following_draw() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Echo", "Test Observer"]);
    let x = timed(&mut sc, A, Battlefield, "Test Timer", 1);
    let y = timed(&mut sc, A, Battlefield, "Test Cell", 1);
    let z = timed(&mut sc, A, Exile, "Test Arrival", 1);
    sc.card(A, Hand, "Test Step");
    let mut s = Script::new(sc.build());
    s.cast("Test Step").pass_all();
    adjust(&mut s, x, true);
    adjust(&mut s, y, true);
    assert_eq!((time(&s, x), time(&s, y)), (1, 1));
    assert!(s.find(A, Hand, "Forest").is_none());
    adjust(&mut s, z, true);
    assert_eq!((time(&s, x), time(&s, y), time(&s, z)), (3, 3, 2));
    assert!(s.find(A, Hand, "Forest").is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 44);
    s.tap("Test Cell", ManaType::Colorless);
    assert_eq!(
        s.st.player(A).mana_pool.amounts[ManaType::Colorless.index()],
        3
    );
}

#[test]
fn cr_608_2c_the_rest_of_a_spell_still_resolves_with_no_choices() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Step");
    let mut s = Script::new(sc.build());
    s.cast("Test Step").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Hand, "Forest").is_some());
}

#[test]
fn reject_unrecognized_counts_recipients_and_time_aliases() {
    for bad in [
        JUMP.replace("Amount$ 3", "Amount$ X"),
        JUMP.replace("Amount$ 3", "Amount$ 0"),
        JUMP.replace("TimeTravel", "TimeTravel | Defined$ Opponent"),
        MANA.replace("Counters.Time", "Counters.Timely"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

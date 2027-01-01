//! D-2281. See docs/rules-notes/d2281-library-counter-spells.md.
use card_model::{CounterKind as C, OptionalCostKind::Casualty, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    player_view, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Pale Falcon";
const FALCON:&str="Name:Test Pale Falcon
ManaCost:1
Types:Creature Bird
PT:1/3
K:etbCounter:SHIELD:1
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouOwn | AffectedZone$ Library | MayLookAt$ You | Description$ Text.
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouOwn+nonLand | AffectedZone$ Library | MayPlay$ True | RaiseCost$ RemoveAnyCounter<1/Any/Creature> | Description$ Text.
Oracle:Text.";
const OPEN:&str="Name:Test Open Pages
ManaCost:1
Types:Artifact
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayPlay$ True | Description$ Text.
Oracle:Text.";
const STONE: &str = "Name:Test Pale Stone\nManaCost:0\nTypes:Artifact\nOracle:";
const STOP: &str = "Name:Test Pale Fog\nManaCost:1\nTypes:Enchantment\nR:Event$ RemoveCounter | ValidCounterType$ STUN | ValidCard$ Permanent.OppCtrl | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Text.";
const SPARK: &str = "Name:Test Grey Spark\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const QUICK: &str = "Name:Test Pale Runner
ManaCost:7
Types:Creature Fox
PT:3/2
S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0
Oracle:Text.";
const GIFT: &str = "Name:Test Twin Gift
ManaCost:0
Types:Instant
K:Casualty:2
A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.
Oracle:Casualty 2\\nText.";
const GRANT:&str="Name:Test Echo Seal
ManaCost:1
Types:Enchantment
S:Mode$ Continuous | Affected$ Instant.wasCastByYou,Sorcery.wasCastByYou | AffectedZone$ Stack | AddKeyword$ Casualty:1 | Description$ Text.
Oracle:Text.";
const ENERGY: &str = "Name:Test Blue Urchin
ManaCost:2
Types:Creature Fish
PT:2/2
A:AB$ Mana | Cost$ SubCounter<1/CHARGE> | Produced$ U | SpellDescription$ Text.
Oracle:Text.";
const DRAW: &str = "Name:Test Blue Letter\nManaCost:U\nTypes:Sorcery\nA:SP$ Draw | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                FALCON,
                OPEN,
                STONE,
                STOP,
                SPARK,
                QUICK,
                GIFT,
                GRANT,
                ENERGY,
                DRAW,
                &GIFT
                    .replace("Twin Gift", "Twin Wave")
                    .replace("ManaCost:0", "ManaCost:U"),
                &ENERGY
                    .replace("Blue Urchin", "Blue Sting")
                    .replace("CHARGE", "P1P1")
                    .replace("PT:2/2", "PT:1/2"),
            ],
            &[],
        ),
        2281,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    let id = sc.card(A, Battlefield, NAME);
    (sc, id)
}
fn top(s: &Script) -> Option<ObjectId> {
    assert!(player_view(&s.st, B).players[0].library_top.is_none());
    assert!(
        seat_view(&s.st, Seat::Spectator).players[0]
            .library_top
            .is_none()
    );
    player_view(&s.st, A).players[0]
        .library_top
        .as_ref()
        .map(|o| o.id)
}
fn offered(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ZoneCast { .. }))
}
fn cast(s: &mut Script) -> &mut Script {
    s.pick("top", |_, o| matches!(o, OptionDesc::ZoneCast { .. }))
}

#[test]
fn each_cast_reveals_the_changed_top_to_the_controller_only_after_paying() {
    let (mut sc, id) = scene();
    sc.counters(id, C::SHIELD, 1);
    let ally = sc.card(A, Battlefield, "Test Blue Urchin");
    sc.counters(ally, C::CHARGE, 1);
    let fox = sc.card(A, Library, "Test Pale Runner");
    let spark = sc.card(A, Library, "Test Grey Spark");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("removing a counter from a creature you control"),
        "{text}"
    );
    assert_eq!(top(&s), Some(spark));
    cast(&mut s);
    assert_eq!(s.kind(), ChoiceKind::RemoveCounters);
    assert_eq!(top(&s), None);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Allocate(vec![1, 0]));
        assert_eq!(g.st.object(id).counters_of(C::SHIELD), 0);
        assert_eq!(top(g), Some(fox));
        assert!(!offered(g));
        g.pass_all();
        cast(g).pass_all();
        assert_eq!(g.st.object(ally).counters_of(C::CHARGE), 0);
        assert!(g.find(A, Battlefield, "Test Pale Runner").is_some());
        assert_eq!(g.count(|e| matches!(e, Event::SpellCast { .. })), 2);
        assert!(!offered(g));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn only_eligible_creatures_and_only_the_chosen_permission() {
    for open in [false, true] {
        let (mut sc, id) = scene();
        sc.counters(id, C::STUN, 1);
        let foreign = sc.card(B, Battlefield, NAME);
        sc.counters(foreign, C::PlusOne, 1);
        let stone = sc.card(A, Battlefield, "Test Pale Stone");
        sc.counters(stone, C::PlusOne, 1);
        sc.card(B, Battlefield, "Test Pale Fog");
        if open {
            sc.card(A, Battlefield, "Test Open Pages");
        }
        sc.card(A, Library, "Test Grey Spark");
        let mut s = Script::new(sc.build());
        assert!(!offered(&s));
        assert_eq!(s.can_cast("Test Grey Spark"), open);
        if open {
            s.cast("Test Grey Spark").pass_all();
            assert_eq!(s.st.player(A).life, 43);
            assert_eq!(s.st.object(id).counters_of(C::STUN), 1);
        }
    }
}

#[test]
fn each_counter_can_pay_for_mana_or_the_spell_once() {
    for n in [1, 2] {
        let (mut sc, _) = scene();
        let fish = sc.card(A, Battlefield, "Test Blue Urchin");
        sc.counters(fish, C::CHARGE, n);
        sc.card(A, Library, "Test Blue Letter");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s), n == 2);
        if n == 2 {
            cast(&mut s).pay().pass_all();
            assert_eq!(s.st.object(fish).counters_of(C::CHARGE), 0);
            assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
        }
    }
}

#[test]
fn a_single_creature_can_pay_both_costs_at_its_resulting_power() {
    for (plus, shield, can) in [(1, 0, false), (1, 1, true), (2, 0, true)] {
        let (mut sc, id) = scene();
        sc.counters(id, C::PlusOne, plus);
        if shield != 0 {
            sc.counters(id, C::SHIELD, shield);
        }
        sc.card(A, Library, "Test Twin Gift");
        let mut s = Script::new(sc.build());
        cast(&mut s);
        assert_eq!(s.kind() == ChoiceKind::PayOptionalCost(Casualty(2)), can);
        if can {
            s.pick("accept", |_, o| matches!(o, OptionDesc::PayCost { .. }));
            // At exactly two power the shield is the only legal choice.
            // One remaining eligible body is sacrificed automatically.
            if s.kind() == ChoiceKind::Sacrifice {
                s.pick("bird", |_, o| *o == OptionDesc::Card { card: id });
            }
            assert_eq!(s.st.stack.len(), 2);
            assert!(s.find(A, Graveyard, NAME).is_some());
            s.pass_all().pass_all().pass_all();
            assert_eq!(s.st.player(A).life, 46);
        } else {
            s.pass_all();
            assert_eq!(s.st.player(A).life, 43);
            assert_eq!(s.st.object(id).counters_of(C::PlusOne), 0);
        }
        assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
    }
}

#[test]
fn granted_casualty_also_uses_the_post_payment_creature() {
    let (mut sc, id) = scene();
    sc.counters(id, C::SHIELD, 1);
    sc.card(A, Battlefield, "Test Echo Seal");
    sc.card(A, Library, "Test Grey Spark");
    let mut s = Script::new(sc.build());
    cast(&mut s);
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Casualty(1)));
    s.respond(Response::Number(1));
    if s.kind() == ChoiceKind::Sacrifice {
        s.pick("bird", |_, o| *o == OptionDesc::Card { card: id });
    }
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 46);
}

#[test]
fn the_permission_is_one_creature_counter_and_cannot_play_lands() {
    let (mut sc, id) = scene();
    sc.counters(id, C::SHIELD, 1);
    let s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. } | OptionDesc::ZoneCast { .. })));
    for bad in [
        FALCON.replace("1/Any/Creature", "2/Any/Creature"),
        FALCON.replace("1/Any/Creature", "1/Any/Permanent"),
        FALCON.replace("1/Any/Creature", "1/P1P1/Creature"),
        FALCON.replace("MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn counter_mana_and_a_sacrifice_together_must_leave_enough_power() {
    for n in [2, 3] {
        let (mut sc, _) = scene();
        let fish = sc.card(A, Battlefield, "Test Blue Sting");
        sc.counters(fish, C::PlusOne, n);
        sc.card(A, Library, "Test Twin Wave");
        let mut s = Script::new(sc.build());
        cast(&mut s);
        assert_eq!(s.kind() == ChoiceKind::PayOptionalCost(Casualty(2)), n == 3);
        if n == 3 {
            s.pick("accept", |_, o| matches!(o, OptionDesc::PayCost { .. }));
        }
        s.pay();
        if n == 3 {
            if s.kind() == ChoiceKind::Sacrifice {
                s.pick("fish", |_, o| *o == OptionDesc::Card { card: fish });
            }
            assert!(s.find(A, Graveyard, "Test Blue Sting").is_some());
            assert_eq!(s.st.stack.len(), 2);
        } else {
            assert_eq!(s.st.object(fish).counters_of(C::PlusOne), 0);
            assert_eq!(s.st.stack.len(), 1);
        }
    }
}

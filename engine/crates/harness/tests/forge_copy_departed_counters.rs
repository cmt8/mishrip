//! D-315. See docs/rules-notes/d315-copy-departed-counters.md.
use card_model::{CounterKind, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{GameConfig, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CRAB: &str = "Name:Test Grove Crab\nManaCost:0\nTypes:Creature Crab\nPT:1/3\nOracle:Text.";
const RELAY: &str = "Name:Test Grove Relay\nManaCost:0\nTypes:Artifact\n\
    T:Mode$ ChangesZone | ValidCard$ Creature.YouCtrl+HasCounters | Origin$ Battlefield | Destination$ Any | TriggerZones$ Battlefield | Execute$ Catch | TriggerDescription$ Text.\n\
    SVar:Catch:DB$ PutCounter | Defined$ Self | CounterType$ EachFromSource | EachFromSource$ TriggeredCardLKICopy\nOracle:Text.";
const BIRD: &str = "Name:Test Grove Bird\nManaCost:0\nTypes:Creature Bird\nPT:2/2\n\
    S:Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Flying | CheckSVar$ H | Description$ Text.\n\
    SVar:H:PlayerCountPropertyYou$LifeLostThisTurn\n\
    T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Graveyard | Execute$ Share | TriggerDescription$ Text.\n\
    SVar:Share:DB$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ EachFromSource | EachFromSource$ TriggeredCardLKICopy\nOracle:When this creature dies, put its counters on target creature you control.";
const RETURN: &str = "Name:Test Silent Walk\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const END: &str = "Name:Test Silent Wind\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Grove Spring\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\n\
    SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ H\nSVar:H:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const LIFE: &str = "Name:Test Still Pool\nManaCost:0\nTypes:Enchantment\n\
    T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | ValidPlayer$ You | CheckSVar$ H | Execute$ Reward | TriggerDescription$ Text.\n\
    SVar:Reward:DB$ Draw | NumCards$ 1\n\
    SVar:H:PlayerCountPropertyYou$LifeLostThisTurn/Times.G\nSVar:G:Count$LifeYouGainedThisTurn\nOracle:Text.";
const PAY: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Rise\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[CRAB, RELAY, BIRD, RETURN, END, DOUBLE, LIFE, PAY, GAIN],
            &[],
        ),
        315,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}

#[test]
fn each_trigger_gets_a_copy_of_every_kind_then_placements_are_replaced() {
    let mut sc = scene();
    let left = sc.card(A, Battlefield, "Test Grove Relay");
    let right = sc.card(A, Battlefield, "Test Grove Relay");
    let from = sc.card(A, Battlefield, "Test Grove Crab");
    sc.card(A, Battlefield, "Test Grove Spring");
    sc.card(A, Hand, "Test Silent Walk");
    sc.counters(from, CounterKind::PlusOne, 2);
    sc.counters(from, CounterKind::CHARGE, 3);
    let mut s = Script::new(sc.build());
    s.cast("Test Silent Walk")
        .target_object(from)
        .pay()
        .pass_all();
    if matches!(s.kind(), engine_core::ChoiceKind::OrderTriggers) {
        s.respond(engine_core::Response::Order(vec![1, 0]));
    }
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for play in [&mut s, &mut loaded] {
        play.pass_all().pass_all();
        for id in [left, right] {
            assert_eq!(play.st.object(id).counters_of(CounterKind::PlusOne), 4);
            assert_eq!(play.st.object(id).counters_of(CounterKind::CHARGE), 6);
        }
        let new = play.find(A, Hand, "Test Grove Crab").unwrap();
        assert_ne!(new, from);
        assert_eq!(play.st.object(new).counters_of(CounterKind::CHARGE), 0);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn a_dying_source_can_put_its_counters_only_on_a_legal_recipient() {
    for removed in [false, true] {
        let mut sc = scene();
        let from = sc.card(A, Battlefield, "Test Grove Bird");
        let to = sc.card(A, Battlefield, "Test Grove Crab");
        sc.counters(from, CounterKind::PlusOne, 2);
        sc.counters(from, CounterKind::CHARGE, 3);
        sc.cards(A, Hand, &["Test Silent Wind", "Test Silent Walk"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Silent Wind")
            .target_object(from)
            .pay()
            .pass_all()
            .target_object(to);
        if removed {
            s.cast("Test Silent Walk")
                .target_object(to)
                .pay()
                .pass_all();
        }
        s.pass_all();
        if removed {
            let fresh = s.find(A, Hand, "Test Grove Crab").unwrap();
            assert_eq!(s.st.object(fresh).counters_of(CounterKind::PlusOne), 0);
        } else {
            assert_eq!(s.st.object(to).counters_of(CounterKind::PlusOne), 2);
            assert_eq!(s.st.object(to).counters_of(CounterKind::CHARGE), 3);
        }
    }
}

#[test]
fn current_turn_gain_and_loss_are_independent_even_for_no_net_change() {
    for (lose, gain) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut sc = scene();
        sc.turn(A, Step::PostcombatMain);
        let bird = sc.card(A, Battlefield, "Test Grove Bird");
        sc.card(A, Battlefield, "Test Still Pool");
        sc.cards(A, Hand, &["Test Fall", "Test Rise"]);
        let mut s = Script::new(sc.build());
        if lose {
            s.cast("Test Fall").pay().pass_all();
        }
        if gain {
            s.cast("Test Rise").pay().pass_all();
        }
        assert_eq!(chars(&s.st, bird).has(Keyword::Flying), lose);
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(s.st.stack.len(), usize::from(lose && gain));
        if lose && gain {
            s.pass_all();
            assert_eq!(s.st.player(A).life, 40);
            assert_eq!(s.st.player(A).drawn_this_turn, 1);
        }
    }
}

#[test]
fn reject_non_departures_extra_amounts_players_and_unknown_life_products() {
    for bad in [
        RELAY.replace(
            "Origin$ Battlefield | Destination$ Any",
            "Origin$ Any | Destination$ Battlefield",
        ),
        RELAY.replace("TriggeredCardLKICopy", "TriggeredNewCardLKICopy"),
        RELAY.replace(
            "EachFromSource$ TriggeredCardLKICopy",
            "EachFromSource$ TriggeredCardLKICopy | CounterNum$ 2",
        ),
        RELAY.replace("Defined$ Self", "ValidTgts$ Player"),
        LIFE.replace("Times.G", "Times.Z"),
        LIFE.replace("CheckSVar$ H", "CheckSVar$ H | SVarCompare$ GE2"),
        LIFE.replace("LifeYouGainedThisTurn", "LifeYouLostThisTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2508. This is a separate placement after token creation.
const LEAVER: &str = "Name:Test Grove Sculptor\nManaCost:2 G\nTypes:Creature Elf\nPT:2/3\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self+HasCounters | TriggerZones$ Battlefield | Execute$ Make | TriggerDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_grove | TokenOwner$ You | RememberTokens$ True | SubAbility$ Place\n\
SVar:Place:DB$ PutCounter | Defined$ Remembered | CounterType$ EachFromSource | EachFromSource$ TriggeredCardLKICopy | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const COPY_TOKEN: &str = "Name:Test Grove Twin\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";

fn sculptor_scene() -> Scenario {
    let cat = forge_test_catalog(
        &[LEAVER, COPY_TOKEN, DOUBLE, END],
        &[(
            "test_grove",
            "Name:Test Grove Shape\nManaCost:no cost\nTypes:Creature Fractal\nPT:0/0\nOracle:",
        )],
    );
    let mut sc = Scenario::new(GameConfig::commander(2), cat, 2508);
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Silent Wind");
    sc
}
#[test]
fn every_created_token_survives_until_the_full_counter_placement_and_receives_every_kind() {
    let mut sc = sculptor_scene();
    sc.cards(A, Battlefield, &["Test Grove Twin", "Test Grove Spring"]);
    let id = sc.card(A, Battlefield, "Test Grove Sculptor");
    sc.counters(id, CounterKind::PlusOne, 2);
    sc.counters(id, CounterKind::CHARGE, 3);
    let mut s = Script::new(sc.build());
    s.cast("Test Silent Wind")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        let tokens: Vec<_> =
            g.st.zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| g.st.object(id).is_token)
                .collect();
        assert_eq!(tokens.len(), 2);
        for id in tokens {
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 4);
            assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 6);
            assert_eq!(chars(&g.st, id).toughness, Some(4));
        }
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn no_counters_means_no_trigger_and_negative_counters_cannot_save_the_token() {
    for n in [0, 1] {
        let mut sc = sculptor_scene();
        let id = sc.card(A, Battlefield, "Test Grove Sculptor");
        if n > 0 {
            sc.counters(id, CounterKind::MinusOne, n);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Silent Wind")
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), n as usize);
        if n > 0 {
            s.pass_all();
        }
        assert!(s.st.zones.battlefield.is_empty());
    }
}
#[test]
fn departed_token_chain_rejects_changed_recipients_or_source() {
    for bad in [
        LEAVER.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        LEAVER.replace("Defined$ Remembered", "Defined$ You"),
        LEAVER.replace("TriggeredCardLKICopy", "Self"),
        LEAVER.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        LEAVER.replace("TokenOwner$ You", "TokenOwner$ You | TokenAmount$ 3"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

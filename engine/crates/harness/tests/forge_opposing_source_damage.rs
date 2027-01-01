//! D-1337. CR 120.9, 603.2c, 608.2h and 118.12.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    events::DamageTarget,
    replacement::Proposed,
    testing::{Scenario, perform_batch},
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Harbor Defender\nManaCost:1\nTypes:Creature Soldier\nPT:1/5\n\
 T:Mode$ DamageDone | ValidSource$ Card.OppCtrl,Emblem.OppCtrl | ValidTarget$ You,Permanent.YouCtrl | TriggerZones$ Battlefield | Execute$ Levy | TriggerDescription$ Text.\n\
 SVar:Levy:DB$ LoseLife | Defined$ TriggeredSourceController | LifeAmount$ 2 | UnlessCost$ 1 | UnlessPayer$ TriggeredSourceController\nOracle:Text.";
const HAIL: &str = "Name:Test Hailstones\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidCards$ Creature | ValidPlayers$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PING: &str = "Name:Test Rain Cloud\nManaCost:1\nTypes:Creature Elemental\nPT:1/3\nA:AB$ DealDamage | Cost$ 0 | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Wind Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str, ping: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, HAIL, ping, TAKE], &[]),
        1337,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
        sc.card(p, Battlefield, "Forest");
    }
    sc.card(A, Battlefield, "Test Rain Cloud");
    sc.card(B, Battlefield, "Test Harbor Defender");
    sc.card(A, Hand, "Test Hailstones");
    sc.card(C, Hand, "Test Wind Theft");
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn the_spell_controller_may_pay_for_each_recipient_separately() {
    let mut sc = scene(WATCH, PING);
    sc.card(B, Battlefield, "Test Rain Cloud");
    let mut s = Script::new(sc.build());
    let id = s.find(B, Battlefield, "Test Harbor Defender").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("that source's controller loses 2 life unless they pay {1}"),
        "{text}"
    );
    s.cast("Test Hailstones").pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!((s.who(), s.options().len()), (B, 3));
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(Response::Order(vec![2, 1, 0])).pass_all();
    assert_eq!(s.who(), A);
    s.pick("decline", |_, o| *o == OptionDesc::Decline)
        .pass_all();
    assert_eq!(s.st.player(A).life, 37);
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay for second", |_, o| *o == OptionDesc::Accept)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 35);
    assert_eq!(s.st.player(B).life, 39);
    assert!(s.st.stack.is_empty());
}

#[test]
fn ignore_your_own_sources_and_unrelated_recipients_and_separate_opponents() {
    let mut sc = scene(WATCH, PING);
    let first = sc.card(A, Battlefield, "Test Rain Cloud");
    let second = sc.card(C, Battlefield, "Test Rain Cloud");
    let own = sc.card(B, Battlefield, "Test Rain Cloud");
    let mut st = sc.build();
    let hit = |source, target| Proposed::Damage {
        source,
        target,
        amount: 1,
        combat: true,
        deathtouch: false,
        lifelink: false,
        traits: Default::default(),
        source_lki: None,
    };
    perform_batch(
        &mut st,
        vec![
            hit(first, DamageTarget::Player(B)),
            hit(first, DamageTarget::Player(B)),
            hit(first, DamageTarget::Object(own)),
            hit(own, DamageTarget::Object(own)),
            hit(own, DamageTarget::Player(B)),
            hit(first, DamageTarget::Player(C)),
            hit(second, DamageTarget::Player(B)),
            hit(second, DamageTarget::Object(first)),
        ],
    );
    let mut v = st
        .pending_triggers
        .iter()
        .map(|t| (t.subject, t.facts.amount))
        .collect::<Vec<_>>();
    v.sort();
    assert_eq!(v, [(Some(first), 1), (Some(first), 2), (Some(second), 1)]);
}

#[test]
fn use_the_current_controller_of_a_live_source_and_last_controller_of_a_sacrificed_one() {
    for sacrifice in [false, true] {
        let ping = PING.replace(
            "Cost$ 0",
            if sacrifice {
                "Cost$ Sac<1/CARDNAME>"
            } else {
                "Cost$ T"
            },
        );
        let mut s = Script::new(scene(WATCH, &ping).build());
        s.activate("Test Rain Cloud")
            .target_player(B)
            .pay()
            .pass_all();
        if !sacrifice {
            s.pass()
                .pass()
                .cast("Test Wind Theft")
                .target("Test Rain Cloud")
                .pay()
                .pass_all();
        }
        s.pass_all();
        let p = if sacrifice { A } else { C };
        assert_eq!(s.who(), p);
        s.pick("decline", |_, o| *o == OptionDesc::Decline);
        assert_eq!(s.st.player(p).life, 38);
    }
}

// D-1868. "That player" identifies the opponent at the time of the hit.
const PRICE: &str = "Name:Test Harbor Defender\nManaCost:1\nTypes:Creature Soldier\nPT:1/5\n\
T:Mode$ DamageDone | ValidSource$ Card.OppCtrl,Emblem.OppCtrl | ValidTarget$ You | TriggerZones$ Battlefield | Execute$ Price | TriggerDescription$ Text.\n\
SVar:Price:DB$ Sacrifice | Defined$ TriggeredSourceController | SacValid$ Permanent\n\
Oracle:Whenever a source an opponent controls deals damage to you, that player sacrifices a permanent.";

#[test]
fn cr_603_2c_that_player_was_the_controller_at_the_hit_no_matter_who_controls_it_later() {
    for spell in [false, true] {
        let mut sc = scene(PRICE, PING);
        let land = sc.card(A, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        let id = s.find(B, Battlefield, "Test Harbor Defender").unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("that player sacrifices a permanent"),
            "{text}"
        );
        if spell {
            s.cast("Test Hailstones").pay().pass_all();
        } else {
            s.activate("Test Rain Cloud")
                .target_player(B)
                .pay()
                .pass_all();
            s.pass()
                .pass()
                .cast("Test Wind Theft")
                .target("Test Rain Cloud")
                .pay()
                .pass_all();
        }
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].facts.player, Some(A));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!((g.kind(), g.who()), (ChoiceKind::Sacrifice, A));
            g.pick("sacrifice a land", |_, o| {
                *o == OptionDesc::Card { card: land }
            });
            assert!(g.find(A, Graveyard, "Forest").is_some());
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn two_opposing_creatures_one_controller_two_triggers_and_no_other_recipients() {
    let mut sc = scene(PRICE, PING);
    let first = sc.card(A, Battlefield, "Test Rain Cloud");
    let second = sc.card(A, Battlefield, "Test Rain Cloud");
    let own = sc.card(B, Battlefield, "Test Rain Cloud");
    let mut st = sc.build();
    let hit = |source, target| Proposed::Damage {
        source,
        target,
        amount: 1,
        combat: true,
        deathtouch: false,
        lifelink: false,
        traits: Default::default(),
        source_lki: None,
    };
    perform_batch(
        &mut st,
        vec![
            hit(first, DamageTarget::Player(B)),
            hit(first, DamageTarget::Player(B)),
            hit(second, DamageTarget::Player(B)),
            hit(first, DamageTarget::Object(own)),
            hit(own, DamageTarget::Player(B)),
            hit(first, DamageTarget::Player(C)),
        ],
    );
    let mut totals = st
        .pending_triggers
        .iter()
        .map(|t| (t.facts.player, t.facts.amount))
        .collect::<Vec<_>>();
    totals.sort();
    assert_eq!(totals, [(Some(A), 1), (Some(A), 2)]);
    for bad in [
        PRICE.replace("that player", "that source's controller"),
        PRICE.replace("Card.OppCtrl,Emblem.OppCtrl", "Card,Emblem"),
        PRICE.replace("ValidTarget$ You", "ValidTarget$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn no_trigger_for_prevented_damage() {
    let watch = WATCH.replace("PT:1/5", "PT:1/5\nK:Absorb:1");
    let mut s = Script::new(scene(&watch, PING).build());
    s.activate("Test Rain Cloud")
        .target("Test Harbor Defender")
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_incompatible_payment_source_and_event_grouping() {
    for s in [
        WATCH.replace("DamageDone", "DamageDoneOnce"),
        WATCH.replace("UnlessPayer$ TriggeredSourceController", "UnlessPayer$ You"),
        WATCH.replace("Card.OppCtrl,Emblem.OppCtrl", "Card.YouCtrl"),
        WATCH.replace("UnlessCost$ 1", "UnlessCost$ T"),
        WATCH.replace("LifeAmount$ 2", "LifeAmount$ X"),
    ] {
        assert!(!forge_test_blockers(&s).is_empty(), "{s}");
    }
}

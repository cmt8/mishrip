//! D-603. See docs/rules-notes/d603-damage-controller.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response,
    events::DamageTarget,
    player_view,
    replacement::Proposed,
    testing::{Scenario, perform_batch},
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Hot Iron";
const IRON: &str = "Name:Test Hot Iron\nManaCost:2\nTypes:Creature Golem\nPT:2/2\n\
 T:Mode$ DamageDone | ValidTarget$ Card.Self | Execute$ Wreck | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Wreck:DB$ Sacrifice | Amount$ N | SacValid$ Permanent | Defined$ TriggeredSourceController\n\
 SVar:N:TriggerCount$DamageAmount\n\
 Oracle:Whenever a source deals damage to Test Hot Iron, that source's controller sacrifices that many permanents.";
const SPARK: &str = "Test Fast Spark";
const DEALER: &str = "Name:Test Fast Spark\nManaCost:2\nTypes:Creature Elemental\nPT:1/4\nA:AB$ DealDamage | Cost$ 0 | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Fast Storm\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(iron: &str, dealer: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[iron, dealer, SPELL, TAKE], &[]),
        603,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
        sc.cards(p, Battlefield, &["Forest"; 3]);
    }
    sc.card(A, Battlefield, SPARK);
    sc.card(B, Battlefield, NAME);
    sc.card(A, Hand, "Test Fast Storm");
    sc.card(C, Hand, "Test Theft");
    sc
}
fn choose(s: &mut Script, player: PlayerId, n: usize) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, player));
    assert!(player_view(&s.st, B).decision.is_none());
    let Primitive::PickN { min, max } = s.decision().prim else {
        panic!()
    };
    assert_eq!((min, max), (n, n));
    s.respond(Response::Pick((0..min).collect()));
    assert_eq!(
        s.count(|e| matches!(e,Event::Sacrificed{player:p,..} if *p==player)),
        n
    );
}
#[test]
fn spells_and_sacrificed_sources_keep_their_controller_even_after_lethal_damage() {
    for spell in [true, false] {
        let mut s =
            Script::new(scene(IRON, &DEALER.replace("Cost$ 0", "Cost$ Sac<1/CARDNAME>")).build());
        let text = rules_text(s.st.card_def(s.find(B, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("a source deals damage")
                && text.contains("that source's controller sacrifices that many permanents"),
            "{text}"
        );
        if spell {
            s.cast("Test Fast Storm");
        } else {
            s.activate(SPARK);
        }
        s.target(NAME).pay().pass_all();
        assert!(s.find(B, Graveyard, NAME).is_some());
        assert_eq!(s.st.stack[0].facts.amount, 2);
        s.pass_all();
        let n = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let Primitive::PickN { min, max } = g.decision().prim else {
                panic!()
            };
            assert_eq!((g.who(), min, max), (A, 2, 2));
            g.respond(Response::Pick(vec![0, 1]));
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(
            saved.count(|e| matches!(e,Event::Sacrificed{player,..} if *player==A)),
            2
        );
    }
}
#[test]
fn use_the_dealers_current_controller_and_only_the_unprevented_amount() {
    for absorb in [0, 1, 2] {
        let iron = if absorb == 0 {
            IRON.into()
        } else {
            IRON.replace("PT:2/2", &format!("PT:2/2\nK:Absorb:{absorb}"))
        };
        let mut s = Script::new(scene(&iron, DEALER).build());
        s.activate(SPARK).target(NAME).pay().pass_all();
        if absorb == 2 {
            assert!(s.st.stack.is_empty());
        } else {
            s.pass()
                .pass()
                .cast("Test Theft")
                .target(SPARK)
                .pay()
                .pass_all()
                .pass_all();
            choose(&mut s, C, 2 - absorb);
        }
    }
}
#[test]
fn simultaneous_combat_damage_tracks_each_dealer_and_total_separately() {
    let mut sc = scene(IRON, DEALER);
    let first = sc.card(A, Battlefield, SPARK);
    let second = sc.card(C, Battlefield, SPARK);
    let target = sc.card(B, Battlefield, NAME);
    let mut st = sc.build();
    let damage = |source, amount| Proposed::Damage {
        source,
        target: DamageTarget::Object(target),
        amount,
        combat: true,
        deathtouch: false,
        lifelink: false,
        traits: Default::default(),
        source_lki: None,
    };
    perform_batch(
        &mut st,
        vec![damage(first, 1), damage(second, 2), damage(first, 2)],
    );
    let mut hits = st
        .pending_triggers
        .iter()
        .map(|t| (t.subject, t.facts.amount))
        .collect::<Vec<_>>();
    hits.sort();
    assert_eq!(hits, [(Some(first), 3), (Some(second), 2)]);
}
#[test]
fn reject_wrong_grouping_source_filter_and_amount() {
    for bad in [
        IRON.replace("DamageDone", "DamageDoneOnce"),
        IRON.replace("Card.Self |", "Card.Self | ValidSource$ Creature |"),
        IRON.replace("DamageAmount", "Amount"),
        IRON.replace("Card.Self", "Card.Self+unsupported"),
        IRON.replace("SacValid$ Permanent", "SacValid$ Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2509. Only marks from previous events are healed.
const HEAL: &str = "Name:Test Hot Iron\nManaCost:3\nTypes:Creature Golem\nPT:3/4\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.Self | ReplaceWith$ Renew | ReplacementResult$ Updated | Description$ Text.\n\
SVar:Renew:DB$ HealDamage | Defined$ ReplacedTarget\nOracle:Text.";
#[test]
fn later_damage_heals_old_marks_without_preventing_damage_or_erasing_counters() {
    let mut sc = scene(HEAL, DEALER);
    let marked = sc.card(B, Battlefield, NAME);
    sc.counters(marked, card_model::CounterKind::CHARGE, 3);
    let mut s = Script::new(sc.build());
    s.cast("Test Fast Storm")
        .target_object(marked)
        .pay()
        .pass_all();
    assert_eq!(s.st.object(marked).damage_marked, 2);
    s.activate(SPARK).target_object(marked).pay();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        assert_eq!(g.st.object(marked).damage_marked, 2);
        assert_eq!(
            g.st.object(marked)
                .counters_of(card_model::CounterKind::CHARGE),
            3
        );
        assert_eq!(
            g.count(|e| matches!(e,Event::DamageRemoved{object} if *object==marked)),
            1
        );
        assert_eq!(g.count(|e| matches!(e, Event::DamagePrevented { .. })), 0);
    }
    assert_eq!(
        s.count(|e| matches!(e, Event::DamageDealt { amount: 2, .. })),
        2
    );
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn simultaneous_hits_do_not_heal_one_another() {
    use engine_core::frames::{ApplyFrame, Frame};
    let mut sc = scene(HEAL, DEALER);
    let first = sc.card(A, Battlefield, SPARK);
    let second = sc.card(C, Battlefield, SPARK);
    let target = sc.card(B, Battlefield, NAME);
    let mut st = sc.build();
    let hit = |source| Proposed::Damage {
        source,
        target: DamageTarget::Object(target),
        amount: 2,
        combat: true,
        deathtouch: false,
        lifelink: false,
        traits: Default::default(),
        source_lki: None,
    };
    let batch = ApplyFrame::new(&st, vec![hit(first), hit(second)]);
    st.frames.push(Frame::Apply(batch));
    let s = Script::new(st);
    assert_eq!(s.count(|e|matches!(e,Event::DamageDealt{target:DamageTarget::Object(o),amount:2,..} if *o==target)),2);
    assert!(s.find(B, Graveyard, NAME).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::DamageRemoved { .. })), 0);
}
#[test]
fn healing_is_not_prevention_or_regeneration() {
    for bad in [
        HEAL.replace("ReplacedTarget", "Self"),
        HEAL.replace("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        HEAL.replace("ValidTarget$ Card.Self", "ValidTarget$ Creature"),
        HEAL.replace("ReplacementResult$ Updated", "ReplacementResult$ Replaced"),
        HEAL.replace("HealDamage", "HealDamage | SubAbility$ Extra"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

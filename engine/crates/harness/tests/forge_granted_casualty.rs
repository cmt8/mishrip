//! D-2374. See docs/rules-notes/d2374-granted-casualty.md.
use card_model::{OptionalCostKind::Casualty, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TUTOR: &str = "Test Ink Tutor";
const GRANT:&str="Name:Test Ink Tutor
ManaCost:2 W B
Types:Creature Bird
PT:1/1
S:Mode$ Continuous | Affected$ Instant.wasCastByYou,Sorcery.wasCastByYou | AffectedZone$ Stack | AddKeyword$ Casualty:1 | Description$ Text.
Oracle:Text.";
const RABBIT: &str = "Name:Test Ink Rabbit\nManaCost:0\nTypes:Creature Rabbit\nPT:1/1\nOracle:";
const HARE: &str = "Name:Test Ink Hare\nManaCost:1\nTypes:Creature Rabbit\nPT:2/2\nOracle:";
const LIGHT: &str = "Test Ink Light";
const GAIN: &str = "Name:Test Ink Light\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const STUDY: &str = "Name:Test Ink Study
ManaCost:BP BP
Types:Sorcery
K:Flashback:GP
A:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.
Oracle:Text.";
const RAY: &str = "Name:Test Ink Ray
ManaCost:X U
Types:Instant
A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ X | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
const LEAVE: &str = "Name:Test Ink Wash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MANA: &str = "Name:Test Ink Clerk\nManaCost:1\nTypes:Creature Human\nPT:1/1\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";

fn scene(giver: &str, spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[giver, spell, RABBIT, HARE, LEAVE, MANA], &[]),
        2374,
    );
    sc.turn(A, Step::PrecombatMain);
    for player in [A, B] {
        sc.library(player, "Forest", 10);
    }
    sc
}
fn announce(s: &mut Script, source: ObjectId, yes: bool) {
    let d = player_view(&s.st, A).decision.unwrap();
    assert_eq!(d.kind, ChoiceKind::PayOptionalCost(Casualty(1)));
    assert_eq!(d.prim, Primitive::PickNumber { min: 0, max: 1 });
    assert_eq!(d.options, [OptionDesc::Card { card: source }]);
    assert!(player_view(&s.st, B).decision.is_none());
    s.respond(Response::Number(u32::from(yes)));
}
fn sacrifice(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.pick(
        "creature",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==id),
    );
}
#[test]
fn losing_the_paid_grant_before_the_cast_event_preserves_the_price_but_loses_only_its_trigger() {
    for sacrifice_paid in [true, false] {
        let mut sc = scene(GRANT, GAIN);
        let paid = sc.card(A, Battlefield, TUTOR);
        let declined = sc.card(A, Battlefield, TUTOR);
        sc.card(A, Hand, LIGHT);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(paid)).join(" ");
        assert!(text.contains("you cast has casualty 1"), "{text}");
        s.cast(LIGHT);
        announce(&mut s, paid, true);
        announce(&mut s, declined, false);
        sacrifice(&mut s, if sacrifice_paid { paid } else { declined });
        assert_eq!(s.st.stack[0].casualty_grants.len(), 1);
        assert_eq!(s.st.stack[0].casualty_grants[0].gained_from, Some(paid.0));
        assert_eq!(s.st.stack.len(), if sacrifice_paid { 1 } else { 2 });
        if !sacrifice_paid {
            s.pass_all().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if sacrifice_paid { 43 } else { 46 });
    }
}
#[test]
fn printed_and_granted_casualty_reserve_different_creatures_and_produce_independent_copies() {
    let spell = GAIN
        .replace("A:SP", "K:Casualty:2\nA:SP")
        .replace("Oracle:Text.", "Oracle:Casualty 2\\nText.");
    let mut sc = scene(GRANT, &spell);
    let first = sc.card(A, Battlefield, TUTOR);
    let second = sc.card(A, Battlefield, TUTOR);
    let small = sc.cards(A, Battlefield, &["Test Ink Rabbit"; 2]);
    let big = sc.card(A, Battlefield, "Test Ink Hare");
    sc.card(A, Hand, LIGHT);
    let mut s = Script::new(sc.build());
    s.cast(LIGHT);
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Casualty(2)));
    s.pick("printed cost", |_, o| {
        matches!(o, OptionDesc::PayCost { .. })
    });
    announce(&mut s, first, true);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        announce(g, second, true);
        for rabbit in &small {
            assert!(!g.options().contains(&OptionDesc::Card { card: big }));
            sacrifice(g, *rabbit);
        }
        assert_eq!(g.options(), [OptionDesc::Card { card: big }]);
        sacrifice(g, big);
        assert_eq!(g.kind(), ChoiceKind::OrderSacrificeCosts);
        g.respond(Response::Order(vec![2, 1, 0]));
        let order: Vec<_> = g
            .events
            .iter()
            .filter_map(|e| match e {
                Event::ZoneChange {
                    old,
                    from: Battlefield,
                    to: Graveyard,
                    ..
                } => Some(*old),
                _ => None,
            })
            .collect();
        assert_eq!(order, [big, small[1], small[0]]);
        assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
        g.respond(Response::Order(vec![2, 1, 0]));
        assert_eq!(g.st.stack.len(), 4);
        for _ in 0..7 {
            g.pass_all();
        }
        assert_eq!(g.st.player(A).life, 52);
        assert_eq!(g.count(|e| matches!(e, Event::CopiedOnStack { .. })), 3);
        assert_eq!(g.count(|e| matches!(e, Event::SpellCast { .. })), 1);
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn flashback_for_life_and_the_sacrifice_are_paid_once_and_the_copy_draws_before_the_original() {
    let mut sc = scene(GRANT, STUDY);
    let source = sc.card(A, Battlefield, TUTOR);
    let rabbit = sc.card(A, Battlefield, "Test Ink Rabbit");
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Graveyard, "Test Ink Study");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Ink Study");
    announce(&mut s, source, true);
    s.pick(
        "life",
        |_, o| matches!(o,OptionDesc::PhyrexianMana{choice} if choice.life==2),
    );
    sacrifice(&mut s, rabbit);
    assert_eq!(s.st.player(A).life, 38);
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 2);
    assert_eq!(s.st.player(A).life, 38);
    assert!(s.find(A, Exile, "Test Ink Study").is_some());
}
#[test]
fn a_trigger_survives_a_grantor_that_leaves_later_and_the_copy_can_retarget_x() {
    let mut sc = scene(GRANT, RAY);
    let source = sc.card(A, Battlefield, TUTOR);
    let rabbit = sc.card(A, Battlefield, "Test Ink Rabbit");
    sc.cards(A, Battlefield, &["Island"; 3]);
    sc.card(A, Hand, "Test Ink Ray");
    sc.card(B, Hand, "Test Ink Wash");
    let mut s = Script::new(sc.build());
    s.cast("Test Ink Ray").x(2);
    announce(&mut s, source, true);
    s.target_player(B).pay();
    sacrifice(&mut s, rabbit);
    s.pass()
        .cast("Test Ink Wash")
        .target_object(source)
        .pass_all()
        .pass_all();
    s.target_player(A).pass_all();
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.player(B).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 38);
}
#[test]
fn a_sacrifice_for_mana_cannot_pay_casualty_too() {
    let enchantment = GRANT.replace("Creature Bird\nPT:1/1", "Enchantment");
    for land in [true, false] {
        let mut sc = scene(&enchantment, &GAIN.replace("ManaCost:0", "ManaCost:U"));
        let source = sc.card(A, Battlefield, TUTOR);
        let only = sc.card(A, Battlefield, "Test Ink Clerk");
        sc.card(A, Hand, LIGHT);
        if land {
            sc.card(A, Battlefield, "Island");
        }
        let mut s = Script::new(sc.build());
        s.cast(LIGHT);
        if land {
            announce(&mut s, source, true);
            assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==only)));
            s.pay();
            sacrifice(&mut s, only);
            assert_eq!(s.st.stack.len(), 2);
        } else {
            assert_eq!(s.kind(), ChoiceKind::PayMana);
            s.pay();
            assert_eq!(s.st.stack.len(), 1);
        }
    }
}
#[test]
fn a_creature_spell_and_an_opponents_instant_have_no_grant() {
    let mut sc = scene(GRANT, GAIN);
    sc.card(A, Battlefield, TUTOR);
    sc.card(B, Battlefield, "Test Ink Rabbit");
    sc.card(A, Hand, "Test Ink Rabbit");
    sc.card(B, Hand, LIGHT);
    let mut s = Script::new(sc.build());
    s.cast("Test Ink Rabbit").pass().cast(LIGHT);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 43);
}
#[test]
fn unknown_values_and_unrelated_scopes_stay_blocked() {
    for (from, to) in [
        ("Casualty:1", "Casualty:2"),
        ("Casualty:1", "Casualty:X"),
        ("Stack", "Hand"),
        ("Instant.wasCastByYou", "Instant"),
        ("Sorcery.wasCastByYou", "Sorcery.OppCtrl"),
        ("AddKeyword", "Condition$ Metalcraft | AddKeyword"),
    ] {
        let bad = GRANT.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn test_clients_can_answer_the_granted_price_and_chosen_order_is_kept_for_identical_costs() {
    use engine_core::Agent;
    let mut sc = scene(GRANT, GAIN);
    sc.cards(A, Battlefield, &[TUTOR, TUTOR]);
    let rabbits = sc.cards(A, Battlefield, &["Test Ink Rabbit"; 2]);
    sc.card(A, Hand, LIGHT);
    let mut s = Script::new(sc.build());
    s.cast(LIGHT);
    let view = player_view(&s.st, A);
    let decision = view.decision.as_ref().unwrap();
    let mut heuristic = ai::HeuristicAgent::new(2374, s.st.catalog.clone());
    let mut random = ai::RandomAgent::new(2374);
    for answer in [
        heuristic.decide(&view, decision),
        random.decide(&view, decision),
    ] {
        assert!(matches!(answer, Response::Number(0..=1)), "{answer:?}");
    }
    s.respond(Response::Number(1)).respond(Response::Number(1));
    sacrifice(&mut s, rabbits[1]);
    sacrifice(&mut s, rabbits[0]);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    let paid: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::ZoneChange {
                old,
                from: Battlefield,
                to: Graveyard,
                ..
            } => Some(*old),
            _ => None,
        })
        .collect();
    assert_eq!(paid, [rabbits[1], rabbits[0]]);
}

#[test]
fn the_only_grant_can_pay_its_own_cost_or_be_spent_for_mana() {
    for mana in [true, false] {
        let grant = GRANT.replace(
            "S:Mode",
            "A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ U | SpellDescription$ Text.\nS:Mode",
        );
        let mut sc = scene(
            &grant,
            &GAIN.replace("ManaCost:0", if mana { "ManaCost:U" } else { "ManaCost:0" }),
        );
        let tutor = sc.card(A, Battlefield, TUTOR);
        let rabbit = mana.then(|| sc.card(A, Battlefield, "Test Ink Rabbit"));
        sc.card(A, Hand, LIGHT);
        let mut s = Script::new(sc.build());
        s.cast(LIGHT);
        announce(&mut s, tutor, true);
        s.pay();
        sacrifice(&mut s, rabbit.unwrap_or(tutor));
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(
            s.count(|e| matches!(e, Event::Sacrificed { .. })),
            if mana { 2 } else { 1 }
        );
        assert_eq!(s.st.stack[0].casualty_grants.len(), 1);
        assert!(s.find(A, Graveyard, TUTOR).is_some());
        s.pass_all();
        assert_eq!(s.st.player(A).life, 43);
    }
}

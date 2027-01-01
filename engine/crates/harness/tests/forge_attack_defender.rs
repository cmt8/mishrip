//! D-272. CR 609.4, 702.3, 508.1. See docs/rules-notes/d272-attack-defender.md.
use card_model::{CounterKind, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WALL: &str =
    "Name:Test Gate Wall\nManaCost:2 W\nTypes:Creature Wall\nPT:2/4\nK:Defender\nOracle:Defender";
const GATE: &str = "Name:Test Gate Key\nManaCost:2\nTypes:Artifact\nS:Mode$ CanAttackDefender | ValidCard$ Creature.YouCtrl+withDefender\nOracle:Creatures you control with defender can attack as though they didn't have defender.";
const LOCK: &str = "Name:Test Gate Lock\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantAttack | ValidCard$ Creature | Target$ You\nOracle:Creatures can't attack you.";
const TEMP: &str = "Name:Test Gate Scout\nManaCost:2 U\nTypes:Creature Scout\nPT:2/3\nK:Defender\nA:AB$ Effect | Cost$ U | StaticAbilities$ Pass | Duration$ UntilHostLeavesPlayOrEOT | SpellDescription$ Text.\nSVar:Pass:Mode$ CanAttackDefender | ValidCard$ Card.EffectSource\nOracle:Defender\\n{U}: This creature can attack this turn as though it didn't have defender.";
const CAST: &str = "Name:Test Gate Pass\nManaCost:0\nTypes:Instant\nA:SP$ Effect | ValidTgts$ Creature.withDefender | RememberObjects$ Targeted | StaticAbilities$ Pass | ForgetOnMoved$ Battlefield | SpellDescription$ Text.\nSVar:Pass:Mode$ CanAttackDefender | ValidCard$ Creature.IsRemembered\nOracle:Target creature with defender can attack this turn as though it didn't have defender.";
const AURA: &str = "Name:Test Gate Seal\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | Affected$ Creature.EnchantedBy | AddToughness$ 1 | Description$ Text.\nOracle:Enchant creature\\nEnchanted creature gets +0/+1.";
fn scenario(cards: &[&str]) -> Scenario {
    let mut all = vec![WALL, GATE, LOCK, TEMP, CAST, AURA];
    all.extend_from_slice(cards);
    let mut sc = Scenario::new(GameConfig::commander(3), forge_test_catalog(&all, &[]), 272);
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attacker(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..}if *attacker==id))
}
fn defender(s: &Script, id: ObjectId) {
    assert!(chars(&s.st, id).has(Keyword::Defender));
    assert!(
        player_view(&s.st, B)
            .battlefield
            .iter()
            .find(|o| o.id == id)
            .unwrap()
            .keywords
            .contains(&Keyword::Defender)
    );
}

#[test]
fn activated_permission_is_limited_to_the_source_and_expires() {
    let mut sc = scenario(&[]);
    let id = sc.card(A, Zone::Battlefield, "Test Gate Scout");
    let wall = sc.card(A, Zone::Battlefield, "Test Gate Wall");
    sc.card(A, Zone::Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.activate("Test Gate Scout").pay().pass_all();
    defender(&s, id);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    assert!(attacker(&s, id));
    assert!(!attacker(&s, wall));
    assert_eq!(player_view(&s.st, A).declaration.len(), 1);
    s.respond(Response::Pick(vec![]));
    let turn = s.st.turn.turn_number;
    for _ in 0..120 {
        if s.st.turn.turn_number != turn
            && s.st.turn.active == A
            && s.st.turn.step == Step::BeginningOfCombat
        {
            break;
        }
        s.pass_all();
    }
    assert_ne!(s.st.turn.turn_number, turn);
    assert_eq!(
        (s.st.turn.active, s.st.turn.step),
        (A, Step::BeginningOfCombat)
    );
    s.pass_all();
    assert_ne!(s.kind(), ChoiceKind::DeclareAttackers);
    defender(&s, id);
}

#[test]
fn remembered_permission_uses_the_target_even_after_the_spell_left() {
    let mut sc = scenario(&[]);
    let walls = sc.cards(A, Zone::Battlefield, &["Test Gate Wall"; 2]);
    sc.card(A, Zone::Hand, "Test Gate Pass");
    let mut s = Script::new(sc.build());
    s.cast("Test Gate Pass")
        .target_object(walls[1])
        .pay()
        .pass_all();
    assert!(s.find(A, Zone::Graveyard, "Test Gate Pass").is_some());
    s.pass_all();
    assert!(attacker(&s, walls[1]));
    assert_eq!(player_view(&s.st, A).declaration.len(), 1);
    defender(&s, walls[1]);
}

#[test]
fn ordinary_requirements_and_restrictions_remain_in_force() {
    let forced = TEMP.replace("Gate Scout", "Gate Guardian").replace(
        "Oracle:",
        "S:Mode$ MustAttack | ValidCreature$ Card.Self\nOracle:",
    );
    let barred = WALL.replace("Gate Wall", "Gate Watch").replace(
        "Oracle:",
        "S:Mode$ CantAttack | ValidCard$ Card.Self\nOracle:",
    );
    let mut sc = scenario(&[&forced, &barred]);
    let sick = sc.card(A, Zone::Battlefield, "Test Gate Wall");
    sc.sick(sick);
    let tapped = sc.card(A, Zone::Battlefield, "Test Gate Wall");
    sc.tapped(tapped);
    sc.card(A, Zone::Battlefield, "Test Gate Watch");
    let id = sc.card(A, Zone::Battlefield, "Test Gate Guardian");
    sc.card(A, Zone::Battlefield, "Test Gate Key");
    sc.card(B, Zone::Battlefield, "Test Gate Lock");
    let mut st = sc.build();
    st.objects.get_mut(&id).unwrap().goaded = vec![B];
    let mut s = Script::new(st);
    s.pass_all();
    assert_eq!(
        s.options(),
        [OptionDesc::Attack {
            attacker: id,
            defender: C
        }]
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(player_view(&s.st, A).declaration.len(), 1);
    defender(&s, id);
    let mut bot = harness::Agents::Heuristic.make(272, 0, &s.st.catalog);
    let response = bot.decide(&player_view(&s.st, A), s.decision());
    s.respond(response);
    assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].defender, C);
    defender(&s, id);
}

#[test]
fn self_qualifications_check_current_characteristics_and_status() {
    for prop in [
        "powerGE3",
        "HasCounters",
        "counters_GE1_P1P1",
        "enchanted,Card.Self+equipped",
    ] {
        for active in [false, true] {
            let card = WALL.replace("Gate Wall", "Gate Post").replace(
                "Oracle:",
                &format!("S:Mode$ CanAttackDefender | ValidCard$ Card.Self+{prop}\nOracle:"),
            );
            let mut sc = scenario(&[&card]);
            let id = sc.card(A, Zone::Battlefield, "Test Gate Post");
            if active {
                if prop.starts_with("enchanted") {
                    let text = card_model::describe::rules_text(sc.st.card_def(id)).join(" ");
                    assert!(text.contains("is enchanted or equipped"), "{text}");
                    let aura = sc.card(B, Zone::Battlefield, "Test Gate Seal");
                    sc.attach(aura, id);
                } else {
                    sc.counters(id, CounterKind::PlusOne, 1);
                }
            }
            let mut s = Script::new(sc.build());
            s.pass_all();
            assert_eq!(attacker(&s, id), active, "{prop}");
            defender(&s, id);
        }
    }
}

#[test]
fn a_conditional_permission_counts_the_right_player() {
    let card=WALL.replace("Gate Wall","Gate Post").replace("Oracle:","S:Mode$ CanAttackDefender | ValidCard$ Card.Self | IsPresent$ Artifact.YouCtrl | Secondary$ True\nOracle:");
    let rock = "Name:Test Gate Rock\nManaCost:1\nTypes:Artifact\nOracle:";
    for owner in [A, B] {
        let mut sc = scenario(&[&card, rock]);
        let id = sc.card(A, Zone::Battlefield, "Test Gate Post");
        sc.card(owner, Zone::Battlefield, "Test Gate Rock");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(attacker(&s, id), owner == A);
    }
}

#[test]
fn only_understood_permissions_and_durations_are_enabled() {
    for valid in [
        "Card.Self | ValidAttacked$ You",
        "Card.Self+unknown",
        "Card.Self+tapped,Creature",
        "Card.Self | Condition$ Unknown",
        "Card.Self+enchanted | IsPresent$ Land",
        "Card.IsRemembered",
        "Card.EffectSource",
    ] {
        assert!(
            !forge_test_blockers(&GATE.replace("Creature.YouCtrl+withDefender", valid)).is_empty(),
            "{valid}"
        );
    }
    assert!(
        !forge_test_blockers(&TEMP.replace("UntilHostLeavesPlayOrEOT", "UntilEndOfCombat"))
            .is_empty()
    );
}

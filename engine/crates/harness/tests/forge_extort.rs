//! D-188. Invented cards for extort. See docs/rules-notes/d188-extort.md.

use ai::HeuristicAgent;
use card_model::{Color, color_identity};
use engine_core::mana::ManaType;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const TAX: &str =
    "Name:Test Ferryman\nManaCost:B\nTypes:Creature Human\nPT:1/1\nK:Extort\nOracle:Extort";
const SPELL: &str = "Name:Test Hatpin\nManaCost:0\nTypes:Artifact\nOracle:";
const BOUNCE: &str = "Name:Test Vacate\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn game(extra: &[&str], lands: &[&str]) -> Scenario {
    let mut list = vec![TAX, SPELL, BOUNCE];
    list.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&list, &[]),
        188,
    );
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Zone::Battlefield, lands);
    sc.card(A, Zone::Hand, "Test Hatpin");
    sc
}

fn life(s: &Script) -> [i32; 4] {
    [A, B, C, D].map(|p| s.st.player(p).life)
}

fn pay(s: &mut Script, color: ManaType) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    assert_eq!(s.who(), A);
    s.pick("pay",|_,o|matches!(o,OptionDesc::PayCost {cost} if card_model::describe::cost_text(cost)=="{W/B}"));
    if s.kind() == ChoiceKind::ChooseHybrid {
        s.pick(
            "color",
            |_, o| matches!(o,OptionDesc::HybridMana {choice} if choice.units().eq([color])),
        );
    }
    s.pay();
}

#[test]
fn optional_hybrid_payment_occurs_on_resolution_and_ignores_reminder_for_identity() {
    for choice in [Some(ManaType::Black), Some(ManaType::White), None] {
        let mut sc = game(&[], &["Plains", "Swamp"]);
        let source = sc.card(A, Zone::Battlefield, "Test Ferryman");
        let mut s = Script::new(sc.build());
        let def = s.st.catalog.get(s.st.object(source).card);
        assert_eq!(color_identity(def), [Color::Black]);
        let text = card_model::describe::rules_text(def).join(" ");
        assert!(text.contains("Extort") && text.contains("{W/B}"), "{text}");
        s.cast("Test Hatpin");
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(player_view(&s.st, B).stack[1].ability_of, Some(source));
        assert_eq!(life(&s), [40; 4]);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        if let Some(mana) = choice {
            pay(&mut s, mana);
            assert_eq!(life(&s), [43, 39, 39, 39]);
            assert_eq!(
                s.count(|e| matches!(e,Event::ManaPaid {player:A,mana:v,..} if *v==[mana])),
                1
            );
        } else {
            s.pick("no", |_, o| *o == OptionDesc::Decline);
            assert_eq!(life(&s), [40; 4]);
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(s.find(A, Zone::Battlefield, "Test Hatpin").is_some());
    }
}

#[test]
fn gain_is_the_actual_total_lost_and_the_controller_gains_only_once() {
    let safe = "Name:Test Unmoved\nManaCost:W\nTypes:Enchantment\n\
        S:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
    let watcher = "Name:Test Record Keeper\nManaCost:W\nTypes:Enchantment\n\
        T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Record | TriggerDescription$ Text.\n\
        SVar:Record:DB$ Draw | NumCards$ 1\nOracle:Text.";
    let mut sc = game(&[safe, watcher], &["Swamp"]);
    sc.cards(
        A,
        Zone::Battlefield,
        &["Test Ferryman", "Test Record Keeper"],
    );
    sc.card(C, Zone::Battlefield, "Test Unmoved");
    let mut s = Script::new(sc.build());
    s.cast("Test Hatpin").pass_all();
    pay(&mut s, ManaType::Black);
    assert_eq!(life(&s), [42, 39, 40, 39]);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
}

#[test]
fn no_payable_color_still_triggers_but_offers_no_payment() {
    let mut sc = game(&[], &["Forest", "Forest"]);
    sc.card(A, Zone::Battlefield, "Test Ferryman");
    let mut s = Script::new(sc.build());
    s.cast("Test Hatpin");
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(life(&s), [40; 4]);
}

#[test]
fn a_granted_instance_and_a_printed_instance_each_offer_payment() {
    let grant = "Name:Test Port Authority\nManaCost:W\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Extort | Description$ Text.\nOracle:Creatures you control have extort.";
    let mut sc = game(&[grant], &["Plains", "Swamp"]);
    let source = sc.card(A, Zone::Battlefield, "Test Ferryman");
    let donor = sc.card(A, Zone::Battlefield, "Test Port Authority");
    let mut s = Script::new(sc.build());
    assert_eq!(
        color_identity(s.st.catalog.get(s.st.object(donor).card)),
        [Color::White]
    );
    s.cast("Test Hatpin");
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 3);
    assert!(
        player_view(&s.st, A).stack[1..]
            .iter()
            .all(|v| v.ability_of == Some(source))
    );
    s.pass_all();
    pay(&mut s, ManaType::White);
    assert_eq!(life(&s), [43, 39, 39, 39]);
    s.pass_all();
    pay(&mut s, ManaType::Black);
    assert_eq!(life(&s), [46, 38, 38, 38]);
}

#[test]
fn an_opponents_spell_does_not_trigger_it_and_removing_the_source_leaves_the_trigger() {
    let mut sc = game(&[], &["Swamp"]);
    let source = sc.card(A, Zone::Battlefield, "Test Ferryman");
    sc.card(B, Zone::Hand, "Test Vacate");
    let mut s = Script::new(sc.build());
    s.cast("Test Hatpin")
        .pass()
        .cast("Test Vacate")
        .target_object(source);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    assert!(!s.st.still_there(source));
    s.pass_all();
    pay(&mut s, ManaType::Black);
    assert_eq!(life(&s), [43, 39, 39, 39]);
}

#[test]
fn the_agent_accepts_and_pays_when_able() {
    let mut sc = game(&[], &["Plains", "Swamp"]);
    sc.card(A, Zone::Battlefield, "Test Ferryman");
    let mut s = Script::new(sc.build());
    let mut agent = HeuristicAgent::new(4, s.st.catalog.clone());
    s.cast("Test Hatpin").pass_all();
    for _ in 0..10 {
        if s.kind() == ChoiceKind::Priority {
            break;
        }
        let r = agent.decide(&player_view(&s.st, A), s.decision());
        s.respond(r);
    }
    assert_eq!(life(&s), [43, 39, 39, 39]);
}

#[test]
fn unsupported_cost_variants_do_not_compile_as_normal_extort() {
    for k in ["Extort:1", "Extort:W", "Extort:", "Extort:1:B"] {
        assert!(
            !forge_test_blockers(&TAX.replace("K:Extort", &format!("K:{k}"))).is_empty(),
            "{k}"
        );
    }
}

#[test]
fn the_extort_permanent_does_not_trigger_for_itself_or_a_spell_copy() {
    let copy = "Name:Test Faint Refrain\nManaCost:0\nTypes:Artifact\n\
        A:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell.";
    let mut sc = game(&[copy], &["Swamp"]);
    sc.card(A, Zone::Battlefield, "Test Faint Refrain");
    sc.cards(A, Zone::Hand, &["Test Ferryman", "Test Vacate"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Ferryman").pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Vacate").target("Test Ferryman");
    let original = s.st.stack[0].id;
    assert_eq!(s.st.stack.len(), 2);
    s.activate("Test Faint Refrain")
        .target_object(original)
        .pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    assert!(s.find(A, Zone::Hand, "Test Ferryman").is_some());
}

#[test]
fn mana_restricted_to_casting_cannot_pay_for_extort() {
    let restricted = "Name:Test Guild Vault\nManaCost:0\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T | Produced$ W | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = game(&[restricted], &[]);
    sc.card(A, Zone::Battlefield, "Test Ferryman");
    sc.card(A, Zone::Battlefield, "Test Guild Vault");
    let mut s = Script::new(sc.build());
    s.cast("Test Hatpin").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(life(&s), [40; 4]);
}

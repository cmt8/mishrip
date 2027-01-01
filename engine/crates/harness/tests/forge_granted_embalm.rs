//! D-2727. See docs/rules-notes/d2727-granted-embalm.md.
use card_model::{Color, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Test River Cloth";
const BIRD: &str = "Test River Bird";
const GRANT:&str="Name:Test River Cloth
ManaCost:3
Types:Artifact
S:Mode$ Continuous | Affected$ Zombie.YouCtrl | AddPower$ 1 | AddToughness$ 1 | Description$ Text.
A:AB$ Pump | Cost$ T | TgtZone$ Graveyard | ValidTgts$ Creature.YouOwn | PumpZone$ Graveyard | KW$ Embalm:CardManaCost | SpellDescription$ Text.
Oracle:A creature card gains embalm until end of turn. The embalm cost is equal to its mana cost.";
const KILL: &str = "Name:Test River Flood\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test River Tomb\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn scene(mana: &str, lands: &[&str], step: Step) -> (Script, ObjectId) {
    let types = if mana == "no cost" {
        "Land Creature Bird"
    } else {
        "Creature Bird"
    };
    let bird =
        format!("Name:{BIRD}\nManaCost:{mana}\nTypes:{types}\nPT:1/4\nK:Flying\nOracle:Text.");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GRANT, &bird, KILL, REMOVE], &[]),
        2727,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, HOST);
    sc.cards(A, Battlefield, lands);
    sc.cards(A, Hand, &["Test River Flood", "Test River Tomb"]);
    let card = sc.card(A, Graveyard, BIRD);
    sc.card(A, Graveyard, "Forest");
    sc.card(B, Graveyard, BIRD);
    let mut s = Script::new(sc.build());
    s.activate(HOST).pay();
    assert_eq!(s.options().len(), 1);
    s.target_object(card);
    (s, card)
}
fn available(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
}
fn copy(s: &Script, boost: bool) {
    let id = s.find(A, Battlefield, BIRD).unwrap();
    assert!(s.st.object(id).is_token);
    let c = chars(&s.st, id);
    assert!(c.has_subtype("Bird") && c.has_subtype("Zombie") && c.has(Keyword::Flying));
    assert_eq!(c.colors, [Color::White]);
    assert!(c.mana_cost.is_none());
    assert_eq!(c.mana_value(), 0);
    let bonus = i32::from(boost);
    assert_eq!((c.power, c.toughness), (Some(1 + bonus), Some(4 + bonus)));
}

#[test]
fn a_lost_grantor_leaves_the_activation_and_the_creature_model_intact() {
    for early in [false, true] {
        let (mut s, card) = scene("1 G", &["Island", "Forest"], Step::PrecombatMain);
        let host = s.find(A, Battlefield, HOST).unwrap();
        let text = rules_text(s.st.card_def(host)).join(" ");
        assert!(
            text.to_lowercase().contains("embalm") && text.contains("mana cost"),
            "{text}"
        );
        s.pass_all();
        if early {
            s.cast("Test River Flood").target_object(host).pass_all();
        }
        assert!(available(&s, card));
        s.activate(BIRD);
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pay();
            assert!(g.find(A, Exile, BIRD).is_some());
            if !early {
                g.cast("Test River Flood").target_object(host).pass_all();
            }
            g.pass_all();
            copy(g, false);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn distinguish_an_absent_cost_zero_wrong_colors_and_the_sorcery_window() {
    for (mana, lands, step, ok) in [
        ("no cost", &[][..], Step::PrecombatMain, false),
        ("0", &[][..], Step::PrecombatMain, true),
        ("1 G", &["Island", "Island"], Step::PrecombatMain, false),
        ("G", &["Forest"], Step::BeginningOfCombat, false),
        ("WU", &["Island"], Step::PostcombatMain, true),
    ] {
        let (mut s, card) = scene(mana, lands, step);
        s.pass_all();
        assert_eq!(available(&s, card), ok, "{mana}");
        if ok {
            s.activate(BIRD);
            if s.kind() == ChoiceKind::ChooseHybrid {
                s.respond(Response::Pick(vec![0]));
            }
            s.pay().pass_all();
            copy(&s, true);
        }
    }
}

#[test]
fn choose_variable_and_phyrexian_costs_on_the_ability() {
    let (mut s, _) = scene("X G", &["Forest", "Island", "Island"], Step::PrecombatMain);
    s.pass_all().activate(BIRD).x(2).pay();
    assert_eq!(s.st.stack[0].x, 2);
    s.pass_all();
    copy(&s, true);
    let (mut s, _) = scene("GP", &[], Step::PrecombatMain);
    s.pass_all().activate(BIRD);
    if s.kind() == ChoiceKind::ChoosePhyrexian {
        s.pick(
            "life",
            |_, o| matches!(o,OptionDesc::PhyrexianMana{choice}if choice.life==2),
        );
    }
    s.pay().pass_all();
    assert_eq!(s.st.player(A).life, 38);
    copy(&s, true);
}

#[test]
fn losing_the_target_or_reaching_cleanup_ends_the_permission() {
    let (mut s, card) = scene("0", &[], Step::PrecombatMain);
    s.cast("Test River Tomb")
        .target_object(card)
        .pass_all()
        .pass_all();
    let ex = s.find(A, Exile, BIRD).unwrap();
    assert!(!available(&s, ex));
    let (mut s, card) = scene("0", &[], Step::End);
    s.pass_all();
    assert!(chars(&s.st, card).abilities.iter().any(|a| a.granted));
    s.pass_all();
    assert!(!chars(&s.st, card).abilities.iter().any(|a| a.granted));
}

#[test]
fn reject_other_targets_costs_or_zones() {
    for bad in [
        GRANT.replace("Creature.YouOwn", "Creature.OppOwn"),
        GRANT.replace("Creature.YouOwn", "Card.YouOwn"),
        GRANT.replace("TgtZone$ Graveyard", "TgtZone$ Hand"),
        GRANT.replace("PumpZone$ Graveyard", "PumpZone$ Battlefield"),
        GRANT.replace("CardManaCost", "CardPower"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn both_faces_of_the_token_keep_the_embalm_exceptions() {
    let bird = "Name:Test River Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/4\nK:Flying\nA:AB$ SetState | Defined$ Self | Cost$ 0 | Mode$ Transform | SpellDescription$ Text.\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test River Newt\nManaCost:no cost\nColors:green\nTypes:Creature Salamander\nPT:3/2\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GRANT, bird], &[]),
        2727,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Battlefield, HOST);
    let id = sc.card(A, Graveyard, BIRD);
    let mut s = Script::new(sc.build());
    s.activate(HOST)
        .target_object(id)
        .pass_all()
        .activate(BIRD)
        .pay()
        .pass_all();
    copy(&s, true);
    let token = s.find(A, Battlefield, BIRD).unwrap();
    s.activate(BIRD).pay().pass_all();
    let c = chars(&s.st, token);
    assert_eq!(c.name, "Test River Newt");
    assert!(c.has_subtype("Salamander") && c.has_subtype("Zombie"));
    assert_eq!(c.colors, [Color::White]);
    assert!(c.mana_cost.is_none());
    assert_eq!(c.power, Some(4));
}

//! D-300. See docs/rules-notes/d300-mobilize.md.
use card_model::{Color, ContinuousEffect, CounterKind};
use engine_core::actions::{GameAction, execute};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HERO: &str = "Test Troop Leader";
const TOKEN: (&str, &str) = (
    "r_1_1_warrior",
    "Name:Test Recruit Token\nManaCost:no cost\nColors:red\nTypes:Creature Warrior\nPT:1/1\nOracle:",
);
const DOUBLE: &str = "Name:Test Twins\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const BOOST: &str = "Name:Test Drum\nManaCost:1\nTypes:Artifact Equipment\nS:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Menace & Mobilize:X | Description$ Text.\nSVar:X:Count$CardPower\nK:Equip:2\nOracle:Text.";
const SMASH: &str = "Name:Test Smash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn hero(k: &str) -> String {
    format!("Name:{HERO}\nManaCost:1\nTypes:Creature Elf\nPT:2/3\n{k}\nOracle:Text.")
}
fn setup(players: u8, k: &str) -> (Scenario, ObjectId) {
    let cat = forge_test_catalog(&[&hero(k), DOUBLE, BOOST, SMASH], &[TOKEN]);
    let mut sc = Scenario::new(GameConfig::commander(players), cat, 300);
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let id = sc.card(A, Zone::Battlefield, HERO);
    (sc, id)
}
fn attack(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    if matches!(s.decision().prim, Primitive::Order) {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    s
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == "Test Recruit Token")
        .collect()
}
fn resume(s: &Script) -> Script {
    let copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(copy.st.state_hash(), s.st.state_hash());
    assert_eq!(copy.next, s.next);
    copy
}
fn advance(s: &mut Script, step: Step) {
    for _ in 0..64 {
        if s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("missed {step:?}");
}

#[test]
fn each_warrior_has_its_own_destination_then_one_delayed_sacrifice() {
    let (mut sc, id) = setup(3, "K:Mobilize:2");
    let source = sc.card(B, Zone::Battlefield, "Test Twins");
    let mut s = attack(sc);
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Mobilize 2") && text.contains("Sacrifice"),
        "{text}"
    );
    assert!(tokens(&s).is_empty());
    s.pass_all();
    let mut s = resume(&s);
    for defender in [C, B] {
        assert!(matches!(s.kind(), ChoiceKind::ChooseDefender { .. }));
        s.pick(
            "destination",
            |_, o| matches!(o,OptionDesc::Attack{defender:d,..} if *d==defender),
        );
    }
    let recruits = tokens(&s);
    assert_eq!(recruits.len(), 2);
    let combat = s.st.combat.as_ref().unwrap();
    for (token, defender) in recruits.iter().copied().zip([C, B]) {
        assert!(s.st.object(token).tapped);
        assert_eq!(
            combat
                .attackers
                .iter()
                .find(|a| a.attacker == token)
                .unwrap()
                .defender,
            defender
        );
        let c = engine_core::layers::chars(&s.st, token);
        assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
        assert_eq!(c.colors, [Color::Red]);
        assert!(c.has_subtype("Warrior"));
    }
    assert_eq!(s.st.player(A).attackers_declared_this_turn.len(), 1);
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, recruits);
    advance(&mut s, Step::PostcombatMain);
    let mut s = resume(&s);
    let card = s.st.object(source).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source,
            controller: B,
            affected: vec![recruits[1]],
            effects: vec![ContinuousEffect::GainControl],
            until_end_of_turn: false,
            card,
        },
    );
    advance(&mut s, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(tokens(&s), [recruits[1]]);
    assert!(s.st.delayed.is_empty());
}

#[test]
fn one_delayed_sacrifice_sees_every_token_created_after_replacement() {
    let (mut sc, _) = setup(2, "K:Mobilize:1");
    sc.card(A, Zone::Battlefield, "Test Twins");
    let mut s = attack(sc);
    s.pass_all();
    assert_eq!(tokens(&s).len(), 2);
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, tokens(&s));
    advance(&mut s, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(tokens(&s).is_empty());
}

#[test]
fn granted_instance_uses_the_departed_attacker_and_its_last_power() {
    let (mut sc, id) = setup(2, "K:Mobilize:1");
    sc.counters(id, CounterKind::PlusOne, 2);
    let equip = sc.card(A, Zone::Battlefield, "Test Drum");
    sc.attach(equip, id);
    sc.card(A, Zone::Hand, "Test Smash");
    let mut s = attack(sc);
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test Smash").target_object(id).pass_all();
    assert!(!s.st.objects.contains_key(&id));
    s.pass_all().pass_all();
    assert_eq!(tokens(&s).len(), 5);
    assert_eq!(s.st.delayed.len(), 2);
    assert!(s.st.delayed.iter().all(|d| d.source == id));
}
#[test]
fn graveyard_count_is_read_on_resolution_and_only_in_your_graveyard() {
    let (mut sc, id) = setup(
        2,
        "K:Mobilize:X\nSVar:X:Count$ValidGraveyard Creature.YouOwn",
    );
    sc.card(A, Zone::Graveyard, HERO);
    sc.card(B, Zone::Graveyard, HERO);
    sc.card(A, Zone::Hand, "Test Smash");
    let mut s = attack(sc);
    s.cast("Test Smash").target_object(id).pass_all().pass_all();
    assert_eq!(tokens(&s).len(), 2);
}
#[test]
fn malformed_counts_and_additional_parameters_are_blocked() {
    for k in [
        "K:Mobilize",
        "K:Mobilize:1:Extra",
        "K:Mobilize:0",
        "K:Mobilize:-2",
        "K:Mobilize:X",
        "K:Mobilize:X\nSVar:X:Count$OtherPower",
    ] {
        let reasons = forge_test_blockers(&hero(k));
        assert!(
            reasons.iter().any(|x| x.contains("Mobilize")),
            "{k} {reasons:?}"
        );
    }
}

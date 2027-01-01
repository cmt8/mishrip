//! D-1038. A card owned by the damage recipient can pay once per counter.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const ORB: &str = "Name:Test Shore Beacon\nManaCost:3\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.OppCtrl | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Exile | WithCountersType$ CHARGE\n\
 S:Mode$ Continuous | Affected$ Bird.YouCtrl,Fox.YouCtrl | AddKeyword$ Deathtouch | AddTrigger$ Raid | Description$ Text.\n\
 SVar:Raid:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Spend | TriggerDescription$ You may spend a charge counter. If you do, draw and make a Crab.\n\
 SVar:Spend:DB$ RemoveCounter | CounterType$ CHARGE | RememberRemoved$ True | Choices$ Card.counters_GE1_CHARGE+OwnedBy TriggeredTarget | ChoiceZone$ Exile | SubAbility$ Read\n\
 SVar:Read:DB$ Draw | ConditionCheckSVar$ Paid | SubAbility$ Make\n\
 SVar:Make:DB$ Token | TokenAmount$ 1 | TokenScript$ test_reef | ConditionCheckSVar$ Paid | SubAbility$ Reset\n\
 SVar:Reset:DB$ Cleanup | ClearRemembered$ True\nSVar:Paid:Count$RememberedSize\nOracle:Text.";
const GULL: &str = "Name:Test Shore Gull\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const FOX: &str = "Name:Test Shore Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const SLAY: &str = "Name:Test Drop Stone\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Break Seal\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test New Shell\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_reef | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const TOKENS: [(&str, &str); 1] = [(
    "test_reef",
    "Name:Test Reef Crab\nManaCost:no cost\nTypes:Creature Crab\nPT:1/1\nOracle:",
)];
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[ORB, GULL, FOX, SLAY, STEAL, MAKE], &TOKENS),
        1038,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, "Test Shore Beacon");
    sc
}
#[test]
fn mark_only_the_graveyard_object_created_by_an_opposing_creatures_death() {
    for (owner, intervene) in [(A, false), (B, false), (B, true)] {
        let mut sc = scene();
        let gull = sc.card(owner, Battlefield, "Test Shore Gull");
        sc.counters(gull, K::CHARGE, 3);
        sc.cards(A, Hand, &["Test Drop Stone", "Test Break Seal"]);
        let mut s = Script::new(sc.build());
        let beacon = s.find(A, Battlefield, "Test Shore Beacon").unwrap();
        let text = rules_text(s.st.card_def(beacon)).join(" ");
        assert!(
            text.contains("charge counter")
                && text.contains("that player owns in exile. If you do, draw a card and create"),
            "{text}"
        );
        s.cast("Test Drop Stone").target_object(gull).pass_all();
        let grave = s.find(owner, Graveyard, "Test Shore Gull").unwrap();
        if owner == A {
            assert!(s.st.stack.is_empty());
            continue;
        }
        assert_eq!(s.st.stack.len(), 1);
        if intervene {
            s.cast("Test Break Seal").target_object(grave).pass_all();
        }
        s.pass_all();
        let gone = s.find(B, Exile, "Test Shore Gull").unwrap();
        assert_ne!(grave, gone);
        assert_eq!(
            s.st.object(gone).counters_of(K::CHARGE),
            u32::from(!intervene)
        );
    }
}
#[test]
fn a_token_dies_but_cannot_be_exiled() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Drop Stone");
    sc.card(B, Hand, "Test New Shell");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test New Shell").pass_all();
    let crab = s.find(B, Battlefield, "Test Reef Crab").unwrap();
    s.cast("Test Drop Stone").target_object(crab).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.zones.exile.is_empty());
}
fn hit(mut sc: Scenario, two: bool) -> Script {
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Shore Gull");
    if two {
        sc.card(A, Battlefield, "Test Shore Fox");
    }
    let mut s = Script::new(sc.build());
    for _ in 0..40 {
        if !s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority {
            return s;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack B", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::OrderTriggers => s.respond(Response::Order(vec![0, 1])),
            k => panic!("{k:?}"),
        };
    }
    panic!("no granted trigger");
}
fn rewards(s: &Script, n: usize) {
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .count(),
        n
    );
    assert_eq!(s.st.zones.list(Hand, A).len(), n);
}
#[test]
fn one_card_owned_by_the_damaged_player_including_unrelated_markers() {
    for take in [true, false] {
        let mut sc = scene();
        let chosen = sc.card(B, Exile, "Island");
        let other = sc.card(B, Exile, "Test Shore Fox");
        let wrong = sc.card(C, Exile, "Island");
        let wrong_zone = sc.card(B, Graveyard, "Test Shore Fox");
        let unmarked = sc.card(B, Exile, "Test Shore Gull");
        sc.counters(unmarked, K::LORE, 4);
        for id in [chosen, other, wrong, wrong_zone] {
            sc.counters(id, K::CHARGE, 2);
        }
        let mut s = hit(sc, false);
        assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.who(), A);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 2);
        assert!(s.options().contains(&OptionDesc::Card { card: other }));
        s.st = load_json(&save_json(&s.st)).unwrap();
        if take {
            s.pick("marked land", |_, o| {
                *o == OptionDesc::Card { card: chosen }
            });
        } else {
            s.respond(Response::Pick(vec![]));
        }
        rewards(&s, usize::from(take));
        assert_eq!(s.st.object(chosen).zone, Exile);
        assert_eq!(
            s.st.object(chosen).counters_of(K::CHARGE),
            2 - u32::from(take)
        );
        for id in [other, wrong, wrong_zone] {
            assert_eq!(s.st.object(id).counters_of(K::CHARGE), 2);
        }
    }
}
#[test]
fn losing_the_attacker_does_not_cancel_its_granted_trigger() {
    let mut sc = scene();
    let id = sc.card(B, Exile, "Forest");
    sc.counters(id, K::CHARGE, 1);
    sc.card(A, Hand, "Test Drop Stone");
    let mut s = hit(sc, false);
    s.cast("Test Drop Stone")
        .target("Test Shore Gull")
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Shore Gull").is_some());
    s.pass_all().respond(Response::Pick(vec![0]));
    assert_eq!(s.st.object(id).counters_of(K::CHARGE), 0);
    rewards(&s, 1);
}
#[test]
fn second_trigger_cannot_reuse_the_last_counter_spent_by_the_first() {
    let mut sc = scene();
    let id = sc.card(B, Exile, "Forest");
    sc.counters(id, K::CHARGE, 1);
    let mut s = hit(sc, true);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().respond(Response::Pick(vec![0]));
    rewards(&s, 1);
    assert_eq!(s.st.object(id).counters_of(K::CHARGE), 0);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.count(|e| matches!(e,Event::CountersRemoved{object,..} if *object==id)),
        1
    );
    rewards(&s, 1);
}
#[test]
fn require_the_exact_owner_counter_and_conditional_followups() {
    for (old, new) in [
        ("counters_GE1_CHARGE", "counters_GE1_LORE"),
        ("ChoiceZone$ Exile", "ChoiceZone$ Graveyard"),
        ("OptionalDecider$ You", "OptionalDecider$ TriggeredTarget"),
        ("OwnedBy TriggeredTarget", "OwnedBy You"),
        (
            "ConditionCheckSVar$ Paid | SubAbility$ Reset",
            "SubAbility$ Reset",
        ),
        (
            "WithCountersType$ CHARGE",
            "WithCountersType$ CHARGE | WithCountersAmount$ -1",
        ),
    ] {
        let bad = ORB.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

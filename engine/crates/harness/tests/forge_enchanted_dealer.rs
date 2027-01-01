//! D-2282. See docs/rules-notes/d2282-enchanted-damage-source.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PACT:&str="Name:Test Ivory Pact
ManaCost:0
Types:Enchantment Aura
K:Enchant:Planeswalker
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Planeswalker | AddAbility$ Raise | Description$ Text.
SVar:Raise:AB$ ChangeZoneAll | Cost$ SubCounter<4/LOYALTY> | Planeswalker$ True | ChangeType$ Creature | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | SpellDescription$ Text.
T:Mode$ DamageDone | ValidSource$ Creature.inZoneBattlefield | ValidTarget$ Planeswalker.EnchantedBy | Execute$ Retaliate | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Retaliate:DB$ Destroy | Defined$ TriggeredSourceLKICopy
Oracle:Whenever a creature deals damage to enchanted planeswalker, destroy that creature.";
const WATCHER: &str = "Name:Test Ivory Watcher\nManaCost:1\nTypes:Planeswalker Toy\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Ivory Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nK:Shroud\nA:AB$ DealDamage | Cost$ 0 | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Shroud";
const BLINK:&str="Name:Test Brief Return
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | SubAbility$ Return | SpellDescription$ Text.
SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Exile target creature you control, then return that card to the battlefield under its owner's control.";
const BOLT: &str = "Name:Test Quick Jolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Ivory Watcher";
const ANIMAL: &str = "Test Ivory Fox";
fn scene(dealer: &str, loyalty: u32) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PACT, WATCHER, dealer, BLINK, BOLT], &[]),
        2282,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Island", 6);
    }
    let aura = sc.card(A, Battlefield, "Test Ivory Pact");
    let host = sc.card(B, Battlefield, NAME);
    sc.counters(host, C::LOYALTY, loyalty);
    sc.attach(aura, host);
    (sc, aura, host)
}

#[test]
fn damage_killing_the_host_still_identifies_the_shrouded_dealer() {
    let (mut sc, aura, host) = scene(FOX, 2);
    let fox = sc.card(A, Battlefield, ANIMAL);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        text.contains("deals damage to enchanted planeswalker, destroy that creature")
            && text.contains("[−4]"),
        "{text}"
    );
    s.activate(ANIMAL).target_object(host).pass_all();
    assert!(s.find(B, Graveyard, NAME).is_some());
    assert!(s.find(A, Graveyard, "Test Ivory Pact").is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(
        (s.st.stack[0].controller, s.st.stack[0].subject),
        (A, Some(fox))
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert!(g.find(A, Graveyard, ANIMAL).is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn two_attackers_produce_two_independent_triggers() {
    let (mut sc, _, host) = scene(FOX, 6);
    let attackers = sc.cards(A, Battlefield, &[ANIMAL, ANIMAL]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    for &attacker in &attackers {
        s.pick("attack", |_, o| {
            *o == OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: host,
            }
        });
    }
    for _ in 0..32 {
        if s.kind() == ChoiceKind::OrderTriggers {
            break;
        }
        s.pass();
    }
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.object(host).counters_of(C::LOYALTY), 2);
    assert_eq!(s.st.stack.len(), 2);
    for id in &attackers {
        assert!(s.st.stack.iter().any(|obj| obj.subject == Some(*id)));
    }
    s.pass_all().pass_all();
    assert!(s.find(A, Battlefield, ANIMAL).is_none());
    assert!(s.find(B, Battlefield, NAME).is_some());
}

#[test]
fn another_walker_prevention_and_spell_sources_do_not_trigger() {
    let (mut sc, _, host) = scene(FOX, 5);
    let other = sc.card(B, Battlefield, NAME);
    sc.counters(other, C::LOYALTY, 4);
    sc.counters(host, C::SHIELD, 1);
    sc.card(A, Battlefield, ANIMAL);
    sc.card(A, Hand, "Test Quick Jolt");
    let mut s = Script::new(sc.build());
    s.activate(ANIMAL).target_object(other).pass_all();
    assert!(s.st.stack.is_empty());
    s.activate(ANIMAL).target_object(host).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(host).counters_of(C::LOYALTY), 5);
    s.cast("Test Quick Jolt").target_object(host).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(host).counters_of(C::LOYALTY), 3);
}

#[test]
fn leaving_and_returning_or_being_indestructible_protects_the_dealer() {
    for blink in [true, false] {
        let (mut sc, _, host) = scene(
            &FOX.replace("Shroud", if blink { "Flying" } else { "Indestructible" }),
            4,
        );
        let old = sc.card(A, Battlefield, ANIMAL);
        sc.card(A, Hand, "Test Brief Return");
        let mut s = Script::new(sc.build());
        s.activate(ANIMAL).target_object(host).pass_all();
        assert_eq!(s.st.stack[0].subject, Some(old));
        if blink {
            s.cast("Test Brief Return").target_object(old).pass_all();
        }
        s.pass_all();
        assert_eq!(s.find(A, Battlefield, ANIMAL).unwrap() != old, blink);
    }
}

#[test]
fn the_walkers_controller_gets_creatures_from_both_graveyards() {
    let (mut sc, _, host) = scene(FOX, 4);
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B] {
        sc.card(p, Graveyard, ANIMAL);
    }
    let mut s = Script::new(sc.build());
    s.pick("granted",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==host && ability.granted));
    assert!(s.find(B, Graveyard, NAME).is_some());
    s.pass_all();
    for owner in [A, B] {
        let fox = s.find(owner, Battlefield, ANIMAL).unwrap();
        assert_eq!(chars(&s.st, fox).controller, B);
    }
}

#[test]
fn require_the_exact_host_dealer_and_instruction() {
    for bad in [
        PACT.replace("Creature.inZoneBattlefield", "Creature.inZoneGraveyard"),
        PACT.replace("Planeswalker.EnchantedBy", "Creature.EnchantedBy"),
        PACT.replace("TriggeredSourceLKICopy", "TriggeredTargetLKICopy"),
        PACT.replace("destroy that creature", "destroy that planeswalker"),
        PACT.replace("Mode$ DamageDone", "Mode$ DamageDone | CombatDamage$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_attachment_filter_also_distinguishes_a_creature_host_from_its_dealer() {
    let text = PACT
        .lines()
        .filter(|line| !line.starts_with("S:") && !line.starts_with("SVar:Raise:"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace("Planeswalker", "Creature")
        .replace("planeswalker", "creature");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                &text,
                FOX,
                "Name:Test White Bear\nManaCost:0\nTypes:Creature Bear\nPT:1/4\nOracle:",
            ],
            &[],
        ),
        2282,
    );
    sc.turn(A, Step::PrecombatMain);
    let aura = sc.card(B, Battlefield, "Test Ivory Pact");
    let host = sc.card(B, Battlefield, "Test White Bear");
    let dealer = sc.card(A, Battlefield, ANIMAL);
    sc.attach(aura, host);
    let mut s = Script::new(sc.build());
    s.activate(ANIMAL).target_object(host).pass_all();
    assert_eq!(s.st.stack[0].subject, Some(dealer));
    s.pass_all();
    assert!(s.find(A, Graveyard, ANIMAL).is_some());
    assert!(s.find(B, Battlefield, "Test White Bear").is_some());
}

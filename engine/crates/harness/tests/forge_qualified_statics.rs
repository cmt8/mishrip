//! D-125. A single defined permanent filtered again in the layer walk. Invented
//! scripts compiled and played. Rule extracts in docs/rules-notes/d125-qualified-statics.md.

use card_model::{CardType, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:1\nTypes:{types}\n{body}\nOracle:Text.")
}

fn scout(body: &str) -> String {
    card(
        "Test Scout",
        "Creature Human Scout",
        &format!("PT:2/2\n{body}"),
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(cards, &[]),
        125,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 8]);
    sc
}

fn pass_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..80 {
        if done(s) {
            return;
        }
        s.pass();
    }
    panic!("unreached decision");
}

// CR 508.1k, 506.4, 613.5 (2026-11-06). Attacking and being tapped are
// independent. The granted ability's source is the bearer, even on the other side.
#[test]
fn as_long_as_attacking_or_untapped() {
    let unit = scout(
        "S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Creature.attacking | AddPower$ 3 | Description$ Text.\n\
         S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.!attacking+!blocking | AddToughness$ 1 | Description$ Text.",
    );
    let charm = card(
        "Test Guard",
        "Enchantment Aura",
        "K:Enchant:Creature\n\
         S:Mode$ Continuous | AffectedDefined$ Enchanted | AddStaticAbility$ Guard | Description$ Text.\n\
         SVar:Guard:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.untapped | AddKeyword$ Reach | Description$ Text.",
    );
    let mut sc = scenario(&[&unit, &charm]);
    let id = sc.card(P0, Zone::Battlefield, "Test Scout");
    let aura = sc.card(P1, Zone::Battlefield, "Test Guard");
    sc.attach(aura, id);
    let mut s = Script::new(sc.build());
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(2), Some(3)));
    assert!(c.has(Keyword::Reach));
    assert!(!chars(&s.st, aura).has(Keyword::Reach));
    pass_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: P1, .. })
    });
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(5), Some(2)));
    assert!(!c.has(Keyword::Reach));
    pass_until(&mut s, |s| s.st.turn.step == Step::PostcombatMain);
    assert_eq!(s.st.player(P1).life, 15);
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(2), Some(3)));
    assert!(!c.has(Keyword::Reach));
}

// CR 122.1, 611.3a (2026-11-06). The threshold is on each source, and an
// additional condition is still required, even when the counter test passes.
#[test]
fn counters_and_a_separate_condition() {
    let unit = scout(
        "A:AB$ PutCounter | Cost$ 1 | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\n\
         S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE2_P1P1 | AddKeyword$ Flying | Description$ Text.\n\
         S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_EQ2_P1P1 | IsPresent$ Artifact.YouCtrl | AddKeyword$ Trample | Description$ Text.",
    );
    let sigil = card("Test Pebble", "Artifact", "");
    let mut sc = scenario(&[&unit, &sigil]);
    let a = sc.card(P0, Zone::Battlefield, "Test Scout");
    let b = sc.card(P1, Zone::Battlefield, "Test Scout");
    sc.card(P0, Zone::Hand, "Test Pebble");
    let mut s = Script::new(sc.build());
    for n in 1..=3 {
        s.activate("Test Scout").pay().pass_all();
        let c = chars(&s.st, a);
        assert_eq!(c.power, Some(2 + n));
        assert_eq!(c.has(Keyword::Flying), n >= 2);
        assert!(!chars(&s.st, b).has(Keyword::Flying));
        assert!(!c.has(Keyword::Trample));
        if n == 2 {
            s.cast("Test Pebble").pay().pass_all();
            assert!(chars(&s.st, a).has(Keyword::Trample));
        }
    }
    assert!(
        card_model::describe::rules_text(s.st.card_def(a))
            .iter()
            .any(|l| l.contains("as long as it has two or more +1/+1 counters on it"))
    );
}

// CR 301.5a, 301.5f, 303.4b (2026-11-06). Moving Equipment changes both
// objects. Neither attachment test may mistake an Aura for Equipment or vice versa.
#[test]
fn equipped_and_enchanted_follow_the_attachment() {
    let unit = scout(
        "S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.equipped | AddPower$ 2 | Description$ Text.\n\
         S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.enchanted | AddKeyword$ Flying | Description$ Text.",
    );
    let kite = card(
        "Test Kite",
        "Artifact Equipment",
        "K:Equip:1\n\
         S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Card.Human | AddKeyword$ Lifelink | Description$ Text.",
    );
    let charm = card(
        "Test Woven Charm",
        "Enchantment Aura",
        "K:Enchant:Creature\n\
         S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature.EnchantedBy Aura.Other | AddToughness$ 1 | Description$ Text.",
    );
    let mut sc = scenario(&[&unit, &kite, &charm]);
    let scout = sc.card(P0, Zone::Battlefield, "Test Scout");
    let other = sc.card(P0, Zone::Battlefield, "Test Golem");
    let eq = sc.card(P0, Zone::Battlefield, "Test Kite");
    sc.attach(eq, scout);
    sc.cards(P0, Zone::Hand, &["Test Woven Charm", "Test Woven Charm"]);
    let mut s = Script::new(sc.build());
    let c = chars(&s.st, scout);
    assert_eq!(c.power, Some(4));
    assert!(c.has(Keyword::Lifelink));
    assert!(!c.has(Keyword::Flying));
    s.activate("Test Kite")
        .target_object(other)
        .pay()
        .pass_all();
    assert!(!chars(&s.st, other).has(Keyword::Lifelink));
    for expected in [2, 4] {
        s.cast("Test Woven Charm")
            .target_object(scout)
            .pay()
            .pass_all();
        let c = chars(&s.st, scout);
        assert_eq!((c.power, c.toughness), (Some(2), Some(expected)));
        assert!(c.has(Keyword::Flying));
        assert!(!c.has(Keyword::Lifelink));
    }
    assert!(
        card_model::describe::rules_text(s.st.card_def(eq))
            .iter()
            .any(|l| l == "Equipped creature has lifelink as long as it's a Human.")
    );
}

// CR 613.1d, 613.6 (2026-11-06). The animated land and its new subtype persist
// through the same walk's layer 7, even though the original filter no longer holds.
#[test]
fn a_qualified_host_keeps_its_set_across_layers() {
    let charm = card(
        "Test Tall Sprout",
        "Enchantment Aura",
        "K:Enchant:Land\n\
         S:Mode$ Continuous | AffectedDefined$ AttachedBy Self | Affected$ Land.nonCreature | AddType$ Creature & Plant | SetPower$ 3 | SetToughness$ 4 | Description$ Text.",
    );
    let mut sc = scenario(&[&charm]);
    let a = sc.card(P0, Zone::Battlefield, "Forest");
    let b = sc.card(P0, Zone::Battlefield, "Forest");
    let aura = sc.card(P0, Zone::Battlefield, "Test Tall Sprout");
    sc.attach(aura, a);
    let st = sc.build();
    let c = chars(&st, a);
    assert!(c.is(CardType::Land) && c.is(CardType::Creature) && c.has_subtype("Plant"));
    assert_eq!((c.power, c.toughness), (Some(3), Some(4)));
    assert!(!chars(&st, b).is(CardType::Creature));
}

// CR 613.8a (2026-11-06). A later effect changes whether an earlier effect
// applies in the same layer. This matters for negative colors as well as keywords.
#[test]
fn color_and_keyword_dependencies() {
    let unit = scout(
        "S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.nonBlue | SetColor$ Red | AddPower$ 3 | Description$ Text.\n\
         S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.withFlying | AddKeyword$ Trample | Description$ Text.",
    );
    let sky = card(
        "Test Sky",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature | SetColor$ Blue | Description$ Text.\n\
         S:Mode$ Continuous | Affected$ Creature | AddKeyword$ Flying | Description$ Text.",
    );
    let mut sc = scenario(&[&unit, &sky]);
    let id = sc.card(P0, Zone::Battlefield, "Test Scout");
    sc.card(P0, Zone::Hand, "Test Sky");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, id).power, Some(5));
    assert!(!chars(&s.st, id).has(Keyword::Trample));
    s.cast("Test Sky").pay().pass_all();
    assert_eq!(chars(&s.st, id).power, Some(2));
    assert!(chars(&s.st, id).has(Keyword::Trample));
}

// CR 613.8a, 301.5a (2026-11-06). An effect that gives an attached Aura
// the Equipment subtype changes a third object's affected set in layer 4.
#[test]
fn an_attachment_can_change_type_in_the_same_layer() {
    let unit = scout(
        "S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.equipped | AddType$ Artifact | Description$ Text.",
    );
    let cloak = card("Test Dull Cloak", "Enchantment Aura", "K:Enchant:Creature");
    let smith = card(
        "Test Smithy",
        "Artifact Equipment",
        "S:Mode$ Continuous | Affected$ Aura | AddType$ Artifact & Equipment | Description$ Text.",
    );
    let mut sc = scenario(&[&unit, &cloak, &smith]);
    let bearer = sc.card(P0, Zone::Battlefield, "Test Scout");
    let aura = sc.card(P1, Zone::Battlefield, "Test Dull Cloak");
    sc.attach(aura, bearer);
    sc.card(P0, Zone::Hand, "Test Smithy");
    let mut s = Script::new(sc.build());
    assert!(!chars(&s.st, bearer).is(CardType::Artifact));
    s.cast("Test Smithy").pay().pass_all();
    assert!(chars(&s.st, aura).has_subtype("Equipment"));
    assert!(chars(&s.st, bearer).is(CardType::Artifact));
}

// CR 506.4 (2026-11-06). The negative role test works in regular selectors too.
#[test]
fn a_nonattacking_target_excludes_the_attacker() {
    let aid = card(
        "Test Shelter",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Creature.!attacking+!blocking | NumDef$ 2 | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&aid]);
    sc.card(P0, Zone::Battlefield, "Test Golem");
    let other = sc.card(P1, Zone::Battlefield, "Test Golem");
    sc.card(P0, Zone::Hand, "Test Shelter");
    let mut s = Script::new(sc.build());
    pass_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: P1, .. })
    });
    s.cast("Test Shelter");
    assert_eq!(s.options().len(), 1);
    s.target_object(other).pay().pass_all();
    assert_eq!(chars(&s.st, other).toughness, Some(5));
}

#[test]
fn unrelated_or_unsupported_qualifications_stay_blocked() {
    let blocked = |defined: &str, filter: &str, rest: &str| {
        forge_test_blockers(&scout(&format!(
            "S:Mode$ Continuous | AffectedDefined$ {defined} | Affected$ {filter} | {rest} | Description$ Text."
        )))
    };
    for (defined, filter, why) in [
        (
            "Self",
            "Creature.powerGE3",
            "static:qualified by power or toughness",
        ),
        // D-260 covers this turn. History from a previous turn is separate.
        ("Self", "Card.attackedLastTurn", "filter:.attackedLastTurn"),
        (
            "Self",
            "Card.attacking+blocking",
            "static:attacking and blocking together",
        ),
        ("Self", "Card.untapped+tapped", "filter:.tapped"),
        ("Self", "Card.equipped,Creature", "filter:alternatives"),
        ("Self", "Card.enchanted+Mystery", "filter:.Mystery"),
        ("Equipped", "Card.Human", "static:AffectedDefined Equipped"),
        (
            "Enchanted",
            "Card.Human",
            "static:Enchanted-without-Enchant",
        ),
        (
            "AttachedBy Self",
            "Creature",
            "static:AffectedDefined AttachedBy Self",
        ),
        (
            "Remembered",
            "Creature",
            "static:AffectedDefined Remembered",
        ),
    ] {
        let b = blocked(defined, filter, "AddPower$ 3");
        assert!(b.iter().any(|x| x == why), "{why}: {b:?}");
    }
    for (rest, why) in [
        (
            "AddHiddenKeyword$ CARDNAME can't block.",
            "static:a rule about one qualifying permanent",
        ),
        (
            "AffectedZone$ Graveyard | AddKeyword$ Flying",
            "AffectedZone:about one object",
        ),
    ] {
        let b = blocked("Self", "Card.untapped", rest);
        assert!(b.iter().any(|x| x == why), "{why}: {b:?}");
    }
}

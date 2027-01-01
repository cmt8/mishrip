//! D-158, docs/rules-notes/d158-entry-characteristics.md. The
//! permanent has the specified characteristics during entry.
use card_model::{CardType as T, Color, CounterKind, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const FISH: &str = "Name:Test Amber Koi\nManaCost:U\nTypes:Creature Fish\nPT:2/3\nOracle:";
const GHOST: &str =
    "Name:Test Scavenger\nManaCost:B\nTypes:Creature Zombie Spirit\nPT:1/1\nOracle:";
const SMASH: &str = "Name:Test Shatter\nManaCost:U\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Mirror\nManaCost:U\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![FISH, GHOST, SMASH, COPY];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        158,
    );
    for player in [P, Q] {
        sc.library(player, "Forest", 10);
    }
    sc.cards(P, Zone::Battlefield, &["Island"; 6]);
    sc.turn(P, Step::PrecombatMain);
    sc
}

fn recall(fields: &str, entering: &str) -> String {
    format!(
        "Name:Test Cloud Recall\nManaCost:U\nTypes:Sorcery\n\
             A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature | {fields}StaticEffect$ Change | SpellDescription$ Text.\n\
             SVar:Change:Mode$ Continuous | Affected$ Card.IsRemembered | {entering}\nOracle:Text."
    )
}

#[test]
fn cr_611_2e_external_replacement_and_trigger_see_an_entering_zombie() {
    let observer = "Name:Test Crypt\nManaCost:U\nTypes:Enchantment\n\
        R:Event$ Moved | ValidCard$ Creature.Zombie | Destination$ Battlefield | ReplaceWith$ DBTap | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.\n\
        SVar:DBTap:DB$ Tap | ETB$ True | Defined$ ReplacedCard\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Zombie | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
        SVar:TrigGain:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let spell = recall("GainControl$ True | ", "AddType$ Zombie | AddColor$ Black").replace(
        "Oracle:Text.",
        "Oracle:Put target creature card from a graveyard onto the battlefield under your control.",
    );
    let mut sc = scene(&[observer, &spell]);
    sc.card(P, Zone::Battlefield, "Test Crypt");
    sc.card(P, Zone::Hand, "Test Cloud Recall");
    let old = sc.card(Q, Zone::Graveyard, "Test Amber Koi");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Recall")
        .target_object(old)
        .pay()
        .pass_all();
    let id = s.find(Q, Zone::Battlefield, "Test Amber Koi").unwrap();
    let c = chars(&s.st, id);
    assert!(c.has_subtype("Zombie") && c.has_subtype("Fish"));
    assert!(c.colors.contains(&Color::Black) && c.colors.contains(&Color::Blue));
    assert_eq!(c.controller, P);
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P).life, 43);
}

#[test]
fn cr_614_12_has_no_abilities_when_entering() {
    let moth = "Name:Test Moth\nManaCost:U\nTypes:Creature Insect\nPT:1/1\nK:Flying\nK:etbCounter:P1P1:3\nOracle:Text.";
    let spell = recall(
        "WithCountersType$ P1P1 | ",
        "AddType$ Spirit | RemoveAllAbilities$ True",
    );
    let mut sc = scene(&[moth, &spell]);
    sc.card(P, Zone::Hand, "Test Cloud Recall");
    let old = sc.card(P, Zone::Graveyard, "Test Moth");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Recall")
        .target_object(old)
        .pay()
        .pass_all();
    let id = s.find(P, Zone::Battlefield, "Test Moth").unwrap();
    let c = chars(&s.st, id);
    assert!(c.has_subtype("Spirit") && !c.has(Keyword::Flying));
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    assert_eq!(c.power, Some(2));
}

#[test]
fn cr_613_7n_after_own_effect_before_counters() {
    let eel = "Name:Test Eel\nManaCost:U\nTypes:Creature Fish\nPT:1/1\n\
        S:Mode$ Continuous | Affected$ Card.Self | SetColor$ Green | Description$ Text.\nOracle:Text.";
    let spell = recall(
        "WithCountersType$ P1P1 | WithCountersAmount$ 2 | ",
        "SetPower$ 4 | SetToughness$ 5 | SetColor$ Black",
    );
    let mut sc = scene(&[eel, &spell]);
    sc.card(P, Zone::Hand, "Test Cloud Recall");
    let old = sc.card(P, Zone::Graveyard, "Test Eel");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Recall")
        .target_object(old)
        .pay()
        .pass_all();
    let id = s.find(P, Zone::Battlefield, "Test Eel").unwrap();
    let c = chars(&s.st, id);
    assert_eq!(c.colors, [Color::Black]);
    assert_eq!((c.power, c.toughness), (Some(6), Some(7)));
}

#[test]
fn cr_707_2_a_later_token_copy_gets_only_the_printed_values() {
    let spell = recall("", "AddType$ Spirit | SetColor$ Black | AddKeyword$ Flying");
    let mut sc = scene(&[&spell]);
    sc.cards(P, Zone::Hand, &["Test Cloud Recall", "Test Mirror"]);
    let old = sc.card(P, Zone::Graveyard, "Test Amber Koi");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Recall")
        .target_object(old)
        .pay()
        .pass_all();
    let id = s.find(P, Zone::Battlefield, "Test Amber Koi").unwrap();
    let c = chars(&s.st, id);
    assert!(c.has_subtype("Spirit") && c.has(Keyword::Flying));
    s.cast("Test Mirror").target_object(id).pay().pass_all();
    let token =
        s.st.zones
            .battlefield
            .iter()
            .find(|&&x| s.st.object(x).is_token)
            .unwrap();
    let copy = chars(&s.st, *token);
    assert_eq!(copy.colors, [Color::Blue]);
    assert!(!copy.has_subtype("Spirit") && !copy.has(Keyword::Flying));
}

#[test]
fn cr_707_5_entering_as_a_copy_keeps_the_resolution_effect() {
    let mimic = "Name:Test Mimic\nManaCost:U\nTypes:Creature Shapeshifter\nPT:0/0\n\
        K:ETBReplacement:Copy:DBCopy:Optional\n\
        SVar:DBCopy:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
    let spell = recall("", "AddType$ Spirit | AddColor$ Black");
    let mut sc = scene(&[mimic, &spell]);
    sc.card(P, Zone::Hand, "Test Cloud Recall");
    let fish = sc.card(P, Zone::Battlefield, "Test Amber Koi");
    let old = sc.card(P, Zone::Graveyard, "Test Mimic");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Recall")
        .target_object(old)
        .pay()
        .pass_all();
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: fish });
    let id = s.find(P, Zone::Battlefield, "Test Mimic").unwrap();
    let c = chars(&s.st, id);
    assert!(c.has_subtype("Spirit") && c.has_subtype("Fish"));
    assert_eq!(c.power, Some(2));
    assert!(c.colors.contains(&Color::Blue) && c.colors.contains(&Color::Black));
}

#[test]
fn cr_611_2c_effect_is_bound_to_the_new_permanent() {
    let spell = recall("", "AddType$ Artifact | RemoveCardTypes$ True");
    let mut sc = scene(&[&spell]);
    sc.cards(P, Zone::Hand, &["Test Cloud Recall", "Test Shatter"]);
    let old = sc.card(P, Zone::Graveyard, "Test Amber Koi");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Recall")
        .target_object(old)
        .pay()
        .pass_all();
    let id = s.find(P, Zone::Battlefield, "Test Amber Koi").unwrap();
    let c = chars(&s.st, id);
    assert_eq!(c.card_types, [T::Artifact]);
    assert!(!c.has_subtype("Fish"));
    assert_eq!(c.power, None);
    s.cast("Test Shatter").target_object(id).pay().pass_all();
    let grave = s.find(P, Zone::Graveyard, "Test Amber Koi").unwrap();
    let c = chars(&s.st, grave);
    assert_eq!(c.card_types, [T::Creature]);
    assert!(c.has_subtype("Fish"));
}

#[test]
fn cr_611_2e_an_enchantment_creature_returns_as_only_an_enchantment() {
    let spirit = "Name:Test Spirit\nManaCost:U\nTypes:Enchantment Creature Spirit\nPT:2/2\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self+Creature | Execute$ TrigReturn | TriggerDescription$ Text.\n\
        SVar:TrigReturn:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Battlefield | StaticEffect$ Change\n\
        SVar:Change:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Enchantment | RemoveCardTypes$ True\nOracle:Text.";
    let mut sc = scene(&[spirit]);
    let old = sc.card(P, Zone::Battlefield, "Test Spirit");
    sc.cards(P, Zone::Hand, &["Test Shatter"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test Shatter")
        .target_object(old)
        .pay()
        .pass_all()
        .pass_all();
    let id = s.find(P, Zone::Battlefield, "Test Spirit").unwrap();
    assert_ne!(id, old);
    let c = chars(&s.st, id);
    assert_eq!(c.card_types, [T::Enchantment]);
    assert!(!c.has_subtype("Spirit"));
    assert_eq!(c.power, None);
    // CR 603.10a. Only a creature at the time of departure returns.
    s.cast("Test Shatter").target_object(id).pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(P, Zone::Graveyard, "Test Spirit").is_some());
}

#[test]
fn cr_611_2c_multiple_targets_and_only_the_returned_objects() {
    let spell = recall(
        "TargetMin$ 2 | TargetMax$ 2 | ",
        "AddType$ Zombie | AddColor$ Black",
    );
    let mut sc = scene(&[&spell]);
    sc.card(P, Zone::Hand, "Test Cloud Recall");
    let a = sc.card(P, Zone::Graveyard, "Test Amber Koi");
    let b = sc.card(Q, Zone::Graveyard, "Test Amber Koi");
    let other = sc.card(Q, Zone::Battlefield, "Test Amber Koi");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Recall")
        .target_object(a)
        .target_object(b)
        .pay()
        .pass_all();
    let n =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&x| chars(&s.st, x).has_subtype("Zombie"))
            .count();
    assert_eq!(n, 2);
    assert!(!chars(&s.st, other).has_subtype("Zombie"));
}

#[test]
fn cr_105_3_static_adds_color_without_clobbering_or_duplicating() {
    let veil = "Name:Test Veil\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
        S:Mode$ Continuous | AffectedDefined$ Enchanted | AddColor$ Blue & Black | Description$ Text.\nOracle:Text.";
    let mut sc = scene(&[veil]);
    sc.card(P, Zone::Hand, "Test Veil");
    let id = sc.card(P, Zone::Battlefield, "Test Amber Koi");
    let mut s = Script::new(sc.build());
    s.cast("Test Veil").target_object(id).pay().pass_all();
    let c = chars(&s.st, id);
    assert_eq!(c.colors.len(), 2);
    assert!(c.colors.contains(&Color::Blue) && c.colors.contains(&Color::Black));
}

#[test]
fn outside_the_supported_entry_shapes_stays_blocked() {
    for extra in [
        "AddColor$ ChosenColor",
        "SetPower$ 2",
        "SetPower$ X | SetToughness$ 1",
        "AddColor$ Black | SetColor$ Green",
        "SetColor$ Green | Duration$ UntilEndOfTurn",
        "RemoveAllAbilities$ True | AddKeyword$ Haste",
        "RemoveAllAbilities$ False",
        "AddType$ Enchantment & Aura | RemoveCardTypes$ True",
        "AddAbility$ ABAny",
        "SetName$ Dusk",
        "AddType$ Forest | RemoveLandTypes$ True",
    ] {
        assert!(
            !forge_test_blockers(&recall("", extra)).is_empty(),
            "{extra}"
        );
    }
    let valid = recall("", "SetColor$ Blue");
    assert!(forge_test_blockers(&valid).is_empty());
    for script in [
        valid.replace("Card.IsRemembered", "Creature.IsRemembered"),
        valid.replace("Continuous", "MayPlay"),
        valid.replace("Destination$ Battlefield", "Destination$ Exile"),
        valid.replace("Mode$ Continuous", "Mode$ Continuous | AB$ Tap"),
        valid.replace("StaticEffect$ Change", "StaticEffect$ Missing"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}

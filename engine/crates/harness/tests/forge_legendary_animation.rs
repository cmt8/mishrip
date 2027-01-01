//! D-1184. See docs/rules-notes/d1184-legendary-animation.md.
use card_model::{AbilityDef, CardType, Keyword, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEY: &str = "Test Brass Key";
const MASK: &str = "Test Folly, Forest Mask";
const KEY_DEF:&str="Name:Test Brass Key
ManaCost:1
Types:Artifact
A:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+Legendary | TriggerZones$ Battlefield | Execute$ Shape | TriggerDescription$ Text.
SVar:Shape:DB$ Animate | Defined$ Self | Types$ Legendary,Artifact,Equipment | Name$ Test Folly, Forest Mask | Duration$ Permanent | Optional$ True | OptionQuestion$ Change? | RemoveAllAbilities$ True | Keywords$ Equip:1 | staticAbilities$ Grant
SVar:Grant:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 2 | AddToughness$ 1 | Description$ Text.
Oracle:Text.";
const HERO: &str =
    "Name:Test Wind Rider\nManaCost:0\nTypes:Legendary Creature Elf\nPT:2/2\nOracle:Text.";
const OWL: &str =
    "Name:Test Gold Owl\nManaCost:0\nTypes:Creature Bird Elemental\nPT:1/1\nOracle:Text.";
const RISE:&str="Name:Test Wake a Hill
ManaCost:0
Types:Instant
A:SP$ PutCounter | ValidTgts$ Land.YouCtrl | CounterType$ P1P1 | CounterNum$ 2 | SubAbility$ Live | SpellDescription$ Text.
SVar:Live:DB$ Animate | Defined$ Targeted | Power$ 1 | Toughness$ 1 | Types$ Creature,Legendary,Elemental | Keywords$ Haste | Name$ Test Bright Peak | Duration$ Permanent
Oracle:Put two +1/+1 counters on target land you control.";
const LAND: &str = "Name:Test Waking Copse
ManaCost:no cost
Types:Land
A:AB$ PutCounter | Cost$ 1 | Defined$ Self | CounterType$ P1P1 | CounterNum$ 2 | SubAbility$ Change | SpellDescription$ Text.
SVar:Change:DB$ Animate | Defined$ Self | Power$ 0 | Toughness$ 0 | Types$ Creature,Elemental | Optional$ True
Oracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                KEY_DEF,
                HERO,
                OWL,
                RISE,
                LAND,
                "Name:Test Rope\nManaCost:1\nTypes:Artifact Equipment\nOracle:Text.",
            ],
            &[],
        ),
        1184,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
#[test]
fn choose_once_on_resolution_then_equip_despite_losing_old_abilities() {
    for accept in [false, true] {
        let mut sc = scene();
        let key = sc.card(A, Battlefield, KEY);
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
        sc.card(B, Battlefield, "Test Gold Owl");
        sc.cards(A, Hand, &["Test Gold Owl", "Test Wind Rider"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(key)).join(" ");
        assert!(text.contains("you may have this artifact become a legendary Equipment artifact named Test Folly, Forest Mask")
            && text.contains("lose all other abilities")
            && text.contains("Equipped creature gets +2/+1"), "{text}");
        s.cast("Test Gold Owl").pass_all();
        assert!(s.st.stack.is_empty());
        assert!(s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==key)));
        s.cast("Test Wind Rider").pass_all().pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick("decide", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        let c = chars(&s.st, key);
        assert_eq!(c.name, if accept { MASK } else { KEY });
        assert_eq!(c.supertypes.contains(&Supertype::Legendary), accept);
        assert_eq!(c.subtypes.iter().any(|s| s == "Equipment"), accept);
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==key)),
            !accept
        );
        assert_eq!(
            c.abilities.iter().any(|&id| matches!(
                s.st.catalog.ability(id),
                AbilityDef::Activated { equip: true, .. }
            )),
            accept
        );
        if !accept {
            continue;
        }
        assert_eq!(c.abilities.len(), 2);
        let hero = s.find(A, Battlefield, "Test Wind Rider").unwrap();
        let owl = s.find(A, Battlefield, "Test Gold Owl").unwrap();
        for target in [hero, owl] {
            s.activate(KEY);
            assert_eq!(s.options().len(), 2);
            s.target_object(target).pay().pass_all();
            s.st = load_json(&save_json(&s.st)).unwrap();
            assert_eq!(s.st.object(key).attached_to, Some(target));
            let h = chars(&s.st, hero);
            let o = chars(&s.st, owl);
            assert_eq!(
                (h.power, h.toughness),
                if target == hero {
                    (Some(4), Some(3))
                } else {
                    (Some(2), Some(2))
                }
            );
            assert_eq!(
                (o.power, o.toughness),
                if target == owl {
                    (Some(3), Some(2))
                } else {
                    (Some(1), Some(1))
                }
            );
        }
    }
}
#[test]
fn fixed_name_and_legendary_preserve_land_type_and_use_the_current_name_for_legends() {
    let mut sc = scene();
    let first = sc.card(A, Battlefield, "Island");
    let second = sc.card(A, Battlefield, "Mountain");
    sc.cards(A, Hand, &["Test Wake a Hill", "Test Wake a Hill"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Wake a Hill").target_object(first).pass_all();
    let c = chars(&s.st, first);
    assert_eq!(c.name, "Test Bright Peak");
    assert!(c.is(CardType::Land) && c.is(CardType::Creature) && c.has(Keyword::Haste));
    assert!(c.supertypes.contains(&Supertype::Legendary));
    assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
    s.cast("Test Wake a Hill").target_object(second).pass_all();
    assert_eq!(s.kind(), ChoiceKind::LegendRule);
    assert_eq!(s.options().len(), 2);
}
#[test]
fn accepting_the_animation_is_independent_of_the_counters() {
    for accept in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Waking Copse");
        sc.card(A, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("become an Elemental creature"), "{text}");
        s.activate("Test Waking Copse").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("choose", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        let c = chars(&s.st, id);
        assert!(c.is(CardType::Land));
        assert_eq!(c.is(CardType::Creature), accept);
        assert_eq!(c.power, accept.then_some(2));
        assert_eq!(
            s.st.object(id)
                .counters_of(card_model::CounterKind::PlusOne),
            2
        );
    }
}
#[test]
fn unsupported_names_equipment_and_optional_changes_fail_closed() {
    let def = KEY_DEF.replace("Types:Artifact", "Types:Artifact Equipment");
    assert!(
        forge_test_blockers(&def).is_empty(),
        "{:?}",
        forge_test_blockers(&def)
    );
    for (from, to) in [
        (MASK, "ChosenName"),
        (MASK, "CARDNAME"),
        ("Optional$ True", "Optional$ False"),
        ("Equip:1", "Equip:"),
        ("Artifact,Equipment", "Artifact,Vehicle"),
        ("RemoveAllAbilities$ True", "RemoveAllAbilities$ False"),
        ("Legendary,Artifact", "Snow,Artifact"),
        ("AffectedDefined$ Equipped", "AffectedDefined$ Enchanted"),
        ("Duration$ Permanent", "Duration$ Perpetual"),
    ] {
        assert!(
            !forge_test_blockers(&def.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

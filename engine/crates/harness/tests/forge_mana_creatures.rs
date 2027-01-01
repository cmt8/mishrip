//! D-2390. CR 605.1–2, 613.1f–g. See docs/rules-notes/d2390-mana-creatures.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Harbor Feast";
const FEAST:&str="Name:Test Harbor Feast
ManaCost:3
Types:Enchantment
S:Mode$ Continuous | Affected$ Creature.YouCtrl+hasManaAbility | AddPower$ 1 | AddToughness$ 2 | Description$ Text.
T:Mode$ Attacks | ValidCard$ Creature.YouCtrl+hasManaAbility | TriggerZones$ Battlefield | Execute$ Ready | TriggerDescription$ Text.
SVar:Ready:DB$ Untap | Defined$ TriggeredAttacker
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | ValidSA$ Spell.ManaSpent GE3 | Execute$ Fresh | TriggerDescription$ Text.
SVar:Fresh:DB$ Untap | ValidTgts$ Creature | SubAbility$ Gain
SVar:Gain:DB$ Pump | Defined$ Targeted | NumAtt$ +2 | NumDef$ +2 | KW$ Trample
Oracle:Text.";
const MAGE: &str = "Name:Test Harbor Pilot\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nA:AB$ Mana | Cost$ 5 T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const DRUM: &str = "Name:Test Harbor Drummer\nManaCost:R\nTypes:Creature Goblin\nPT:1/1\nT:Mode$ TapsForMana | ValidCard$ Land | Activator$ You | Execute$ More | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\nSVar:More:DB$ Mana | Produced$ G | Amount$ 1\nOracle:Text.";
const PUP: &str = "Name:Test Harbor Pup\nManaCost:0\nTypes:Creature Dog\nPT:1/1\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Harbor Flag\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddAbility$ Add | Description$ Text.\nSVar:Add:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Harbor Fog\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";
const TOLL: &str = "Name:Test Harbor Toll\nManaCost:1\nTypes:Artifact\nS:Mode$ RaiseCost | Type$ Spell | Amount$ 1 | Description$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Harbor Bell\nManaCost:2\nTypes:Artifact\nOracle:";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[FEAST, MAGE, DRUM, PUP, GIFT, LOSS, TOLL, BELL], &[]),
        2390,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Plains", 7);
    }
    let source = sc.card(A, Battlefield, NAME);
    let text = rules_text(sc.st.card_def(source)).join(" ");
    assert_eq!(
        text.matches("you control with a mana ability").count(),
        2,
        "{text}"
    );
    sc
}
fn check(s: &Script, id: ObjectId, boosted: bool) {
    let c = chars(&s.st, id);
    assert_eq!(
        (c.power, c.toughness),
        if boosted {
            (Some(2), Some(3))
        } else {
            (Some(1), Some(1))
        }
    );
}
#[test]
fn the_bonus_reads_abilities_after_grants_or_losses_even_if_they_cannot_be_activated() {
    let mut sc = scene(Step::PrecombatMain);
    let [pilot, drum, pup] = sc
        .cards(
            A,
            Battlefield,
            &[
                "Test Harbor Pilot",
                "Test Harbor Drummer",
                "Test Harbor Pup",
            ],
        )
        .try_into()
        .unwrap();
    let foe = sc.card(B, Battlefield, "Test Harbor Pilot");
    sc.cards(A, Hand, &["Test Harbor Flag", "Test Harbor Fog"]);
    let mut s = Script::new(sc.build());
    check(&s, pilot, true);
    check(&s, drum, true);
    check(&s, pup, false);
    check(&s, foe, false);
    s.cast("Test Harbor Flag").pay().pass_all();
    check(&s, pup, true);
    check(&s, drum, true);
    s.cast("Test Harbor Fog").pay().pass_all();
    for id in [pilot, drum, pup, foe] {
        check(&s, id, false);
    }
}
#[test]
fn a_mana_creature_untaps_and_keeps_attacking() {
    for (name, trigger) in [
        ("Test Harbor Pilot", true),
        ("Test Harbor Drummer", true),
        ("Test Harbor Pup", false),
    ] {
        let mut sc = scene(Step::BeginningOfCombat);
        let attacker = sc.card(A, Battlefield, name);
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        assert!(s.st.object(attacker).tapped);
        assert_eq!(s.st.stack.len(), usize::from(trigger));
        if trigger {
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pass_all();
        }
        assert_eq!(s.st.object(attacker).tapped, !trigger);
        assert_eq!(
            s.st.combat.as_ref().unwrap().attackers[0].attacker,
            attacker
        );
    }
}
#[test]
fn the_cast_trigger_uses_actual_spending_and_can_target_an_untapped_opponent() {
    for taxed in [false, true] {
        let mut sc = scene(Step::PrecombatMain);
        let pup = sc.card(B, Battlefield, "Test Harbor Pup");
        sc.cards(A, Battlefield, &["Forest"; 3]);
        if taxed {
            sc.card(B, Battlefield, "Test Harbor Toll");
        }
        sc.card(A, Hand, "Test Harbor Bell");
        let mut s = Script::new(sc.build());
        s.cast("Test Harbor Bell").pay();
        if taxed {
            s.target_object(pup).pass_all();
            let c = chars(&s.st, pup);
            assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
            assert!(c.has(Keyword::Trample));
        } else {
            check(&s, pup, false);
        }
        assert_eq!(s.st.stack.len(), 1);
    }
}
#[test]
fn unsupported_qualifiers_and_ability_grants_are_rejected() {
    for bad in [
        FEAST.replace("hasManaAbility", "!hasManaAbility"),
        FEAST.replace("hasManaAbility", "hasManaAbility+Other"),
        FEAST.replace("AddPower$ 1", "AddKeyword$ Haste | AddPower$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

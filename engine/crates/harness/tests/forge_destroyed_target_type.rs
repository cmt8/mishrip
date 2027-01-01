//! D-2453. CR 608.2b,h, 614.6, 701.8, 702.12b, 702.89a and 702.190a.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Ruin";
const CUT: &str = "Name:Trial Ruin
ManaCost:0
Types:Sorcery
K:Sneak:B
A:SP$ Destroy | ValidTgts$ Creature,Enchantment | RememberDestroyed$ True | SubAbility$ Cost | SpellDescription$ Text.
SVar:Cost:DB$ LoseLife | LifeAmount$ 3 | ConditionDefined$ RememberedLKI | ConditionPresent$ Enchantment | ConditionCompare$ GE1 | ConditionDescription$ Text. | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Sneak {B}\\nDestroy target creature or enchantment. If an enchantment was destroyed this way, pay a life penalty.";
const GOD: &str =
    "Name:Trial Bloom\nManaCost:1\nTypes:Enchantment Creature Plant\nPT:1/2\nOracle:Text.";
const SOUL: &str = "Name:Trial Lamp\nManaCost:1\nTypes:Enchantment\nOracle:Text.";
const SCOUT: &str = "Name:Trial Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/3\nOracle:Text.";
const LOCK: &str =
    "Name:Trial Shelter\nManaCost:1\nTypes:Enchantment\nK:Indestructible\nOracle:Text.";
const SHIELD: &str = "Name:Trial Coat\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Permanent:permanent\nK:Umbra armor\nOracle:Text.";
const SAVE: &str = "Name:Trial Save\nManaCost:0\nTypes:Instant\nA:SP$ Regenerate | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Trial Rift\nManaCost:2\nTypes:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Out | Description$ Text.
SVar:Out:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";
const SKY: &str = "Name:Trial Day\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddType$ Enchantment | Description$ Text.\nOracle:Creatures you control are also enchantments.";
const BELOW: &str = "Name:Trial Night\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouOwn | AffectedZone$ Graveyard | AddType$ Enchantment | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(CUT), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[CUT, GOD, SOUL, SCOUT, LOCK, SHIELD, SAVE, EXILE, SKY, BELOW],
            &[],
        ),
        2453,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Swamp", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn check_each_card_type_on_the_destroyed_permanent_even_if_exiled() {
    for (name, exile, token, life) in [
        ("Trial Fox", false, false, 40),
        ("Trial Lamp", false, false, 37),
        ("Trial Bloom", false, false, 37),
        ("Trial Bloom", true, false, 37),
        ("Trial Bloom", false, true, 37),
    ] {
        let mut sc = scene();
        let id = sc.card(B, Battlefield, name);
        if exile {
            sc.card(A, Battlefield, "Trial Rift");
        }
        if token {
            sc.st.objects.get_mut(&id).unwrap().is_token = true;
        }
        let mut s = Script::new(sc.build());
        let spell = s.find(A, Hand, NAME).unwrap();
        let desc = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
        assert!(
            desc.contains("if an enchantment was destroyed this way")
                && desc.contains("lose 3 life"),
            "{desc}"
        );
        s.cast(NAME).target_object(id).pay().pass_all();
        assert_eq!(s.st.player(A).life, life);
        assert_eq!(s.st.player(B).life, 40);
        if !token {
            assert!(
                s.find(B, if exile { Exile } else { Graveyard }, name)
                    .is_some()
            );
        }
    }
}
#[test]
fn use_last_known_types_instead_of_the_graveyard_card() {
    for day in [false, true] {
        let mut sc = scene();
        let id = sc.card(B, Battlefield, "Trial Fox");
        sc.card(
            B,
            Battlefield,
            if day { "Trial Day" } else { "Trial Night" },
        );
        let mut s = Script::new(sc.build());
        assert_eq!(chars(&s.st, id).is(CardType::Enchantment), day);
        s.cast(NAME).target_object(id).pay().pass_all();
        let grave = s.find(B, Graveyard, "Trial Fox").unwrap();
        assert_eq!(chars(&s.st, grave).is(CardType::Enchantment), !day);
        assert_eq!(s.st.player(A).life, if day { 37 } else { 40 });
    }
}
#[test]
fn indestructible_regeneration_umbra_armor_and_shields_stop_the_loss() {
    for stop in ["indestructible", "regenerate", "armor", "shield"] {
        let mut sc = scene();
        let name = if stop == "indestructible" {
            "Trial Shelter"
        } else {
            "Trial Bloom"
        };
        let id = sc.card(B, Battlefield, name);
        match stop {
            "armor" => {
                let aura = sc.card(B, Battlefield, "Trial Coat");
                sc.attach(aura, id);
            }
            "regenerate" => {
                sc.card(A, Hand, "Trial Save");
            }
            "shield" => sc.counters(id, CounterKind::SHIELD, 1),
            _ => {}
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(id).pay();
        if stop == "regenerate" {
            s.cast("Trial Save").target_object(id).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.find(B, Battlefield, name), Some(id));
        assert_eq!(s.st.player(A).life, 40);
        if stop == "armor" {
            assert!(s.find(B, Graveyard, "Trial Coat").is_some());
        }
    }
}
#[test]
fn sneak_returns_the_unblocked_attacker_after_target_selection() {
    let mut sc = scene();
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Trial Bloom");
    let other = sc.card(B, Battlefield, "Trial Lamp");
    sc.card(A, Battlefield, "Swamp");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    assert_eq!(s.st.turn.step, Step::DeclareBlockers);
    for self_target in [true, false] {
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.cast_with(NAME)
            .target_object(if self_target { attacker } else { other })
            .pay();
        assert_eq!(g.kind(), ChoiceKind::ReturnToHand);
        g.pick("return", |_, o| *o == OptionDesc::Card { card: attacker })
            .pass_all();
        assert!(g.find(A, Hand, "Trial Bloom").is_some());
        assert_eq!(g.st.player(A).life, if self_target { 40 } else { 37 });
    }
}
#[test]
fn other_counts_and_unlinked_conditions_remain_blocked() {
    for bad in [
        CUT.replace("RememberDestroyed$ True", "RememberDestroyed$ False"),
        CUT.replace("ConditionCompare$ GE1", "ConditionCompare$ GE2"),
        CUT.replace(
            "Enchantment | ConditionCompare",
            "Enchantment.YouCtrl | ConditionCompare",
        ),
        CUT.replace("was destroyed this way", "died"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

//! D-2722. A granted attack trigger with two complementary placement instructions.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Jade Ledger";
const GEAR: &str = "Name:Test Jade Ledger\nManaCost:0\nTypes:Artifact Book Equipment\nK:Job select\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddType$ Shaman | AddTrigger$ OnAttack | Description$ Text.\n\
SVar:OnAttack:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Pick | TriggerZones$ Battlefield | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Pick:DB$ ChooseCard | Mandatory$ True | ChoiceZone$ Hand | Choices$ Creature.YouOwn | ChoiceTitle$ Pick | SubAbility$ Attack\n\
SVar:Attack:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | Defined$ ChosenCard | ConditionDefined$ ChosenCard | ConditionPresent$ Card.Enchantment | Tapped$ True | Attacking$ True | SubAbility$ Other\n\
SVar:Other:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | Defined$ ChosenCard | ConditionDefined$ ChosenCard | ConditionPresent$ Card.nonEnchantment | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearChosenCard$ True\nK:Equip:2\nOracle:Job select\\nEquip {2}";
const HERO: (&str, &str) = (
    "c_1_1_hero",
    "Name:Test Dawn Hero\nManaCost:no cost\nTypes:Creature Hero\nPT:1/1\nOracle:",
);
const BIRD: &str = "Name:Test Sky Hawk\nManaCost:3\nTypes:Creature Bird\nPT:2/2\nOracle:Text.";
const OWL: &str = "Name:Test Star Owl\nManaCost:4\nTypes:Enchantment Creature Bird\nPT:3/3\nT:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ Text.\nSVar:Heal:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
const ROOT: &str = "Name:Test Star Root\nManaCost:R\nTypes:Enchantment Creature Plant\nPT:5/5\nS:Mode$ Continuous | AffectedDefined$ Self | RemoveType$ Creature | CheckSVar$ N | SVarCompare$ LT3 | Description$ Text.\nSVar:N:Count$Devotion.Red\nOracle:Text.";
const CUT: &str = "Name:Test Burn Ledger\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GEAR, BIRD, OWL, CUT, ROOT], &[HERO]),
        2722,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc
}
fn attack(hand: &[&str], destroy: bool) -> Script {
    let mut sc = scene();
    let host = sc.card(A, Battlefield, "Test Sky Hawk");
    let gear = sc.card(B, Battlefield, NAME);
    sc.attach(gear, host);
    sc.cards(A, Hand, hand);
    sc.cards(B, Hand, &["Test Burn Ledger", "Test Star Owl"]);
    let mut s = Script::new(sc.build());
    assert!(chars(&s.st, host).has_subtype("Shaman"));
    let text = rules_text(s.st.card_def(gear)).join(" ");
    assert!(
        text.contains("an enchantment") && text.contains("tapped and attacking"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: host,
            defender: B,
        }
    });
    assert_eq!(s.st.stack.len(), 1);
    if destroy {
        s.pass()
            .cast("Test Burn Ledger")
            .target_object(gear)
            .pass_all();
    }
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
    for p in [B, C] {
        assert!(player_view(&s.st, p).decision.is_none());
    }
    s
}
#[test]
fn job_select_attaches_and_grants_the_subtype() {
    let mut sc = scene();
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().pass_all();
    let gear = s.find(A, Battlefield, NAME).unwrap();
    let token = s.st.object(gear).attached_to.unwrap();
    let c = chars(&s.st, token);
    assert!(c.has_subtype("Hero") && c.has_subtype("Shaman"));
}
#[test]
fn enchantment_enters_attacking_a_different_defender_after_the_equipment_leaves() {
    let mut s = attack(&["Test Sky Hawk", "Test Star Owl", "Forest"], true);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let owl = g.find(A, Hand, "Test Star Owl").unwrap();
        g.pick("enchantment", |_, o| *o == OptionDesc::Card { card: owl });
        let id = g.find(A, Battlefield, "Test Star Owl").unwrap();
        assert!(g.st.object(id).tapped);
        assert_eq!(g.kind(), ChoiceKind::ChooseDefender { attacker: id });
        g.pick("different defender", |_, o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: C,
            }
        });
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.player(A).attackers_declared_this_turn.len(), 1);
        assert_eq!(g.st.combat.as_ref().unwrap().attackers.len(), 2);
        assert!(g.find(A, Hand, "Test Sky Hawk").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_nonmatching_creature_enters_untapped_and_a_noncreature_enchantment_is_not_attacking() {
    for (name, tapped, creature) in [
        ("Test Sky Hawk", false, true),
        ("Test Star Root", true, false),
    ] {
        let mut s = attack(&[name], false);
        s.respond(Response::Pick(vec![0]));
        let id = *s.st.zones.battlefield.last().unwrap();
        assert_eq!(s.name(id), name);
        assert_eq!(s.st.object(id).tapped, tapped);
        assert_eq!(chars(&s.st, id).is(CardType::Creature), creature);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
    }
}
#[test]
fn a_decline_and_a_private_miss_leave_the_hand_intact() {
    for name in ["Test Star Owl", "Forest"] {
        let mut s = attack(&[name], false);
        s.respond(Response::Pick(vec![]));
        assert!(s.find(A, Hand, name).is_some());
        assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
    }
}
#[test]
fn mismatched_conditions_or_two_placements_stay_blocked() {
    let grant = GEAR
        .replace("K:Job select\n", "")
        .replace("Job select\\nEquip", "Equip");
    assert!(forge_test_blockers(&grant).is_empty());
    for bad in [
        grant.replace("Card.nonEnchantment", "Card.nonArtifact"),
        grant.replace("Attacking$ True", "Attacking$ TriggeredDefender"),
        grant.replace("ConditionDefined$ ChosenCard", "ConditionDefined$ Self"),
        grant.replace("Mandatory$ True", "Mandatory$ False"),
        grant.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        grant.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

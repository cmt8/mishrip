//! D-439. See docs/rules-notes/d439-returned-aura-host.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ghost Mantle";
const ELF: &str = "Test Dusk Elf";
const ROLE: &str = "Name:Test Ghost Mask\nManaCost:no cost\nTypes:Enchantment Aura Role\nK:Enchant:Creature\nS:Mode$ Continuous | Affected$ Creature.EnchantedBy | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Ghost Mantle
ManaCost:0
Types:Instant
A:SP$ Animate | Triggers$ WhenDies | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.
SVar:WhenDies:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Return | TriggerController$ TriggeredCardController | TriggerDescription$ Text.
SVar:Return:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Defined$ TriggeredNewCardLKICopy | Tapped$ True | SubAbility$ Wear
SVar:Wear:DB$ Token | TokenScript$ test_mask | TokenOwner$ You | AttachedTo$ TriggeredNewCardLKICopy
Oracle:Target creature you control gains a triggered ability until end of turn.";
const CREATURE: &str = "Name:Test Dusk Elf\nManaCost:1\nTypes:Creature Elf\nPT:2/3\nOracle:";
const KILL: &str = "Name:Test Dusk Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REANIMATE: &str = "Name:Test Other Return\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Text.";
const CALL: &str = "Name:Test Call Fox\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_fox | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Dusk Fox\nManaCost:no cost\nTypes:Creature Fox\nPT:1/1\nOracle:";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SPELL, CREATURE, KILL, REANIMATE, CALL],
            &[("test_mask", ROLE), ("test_fox", FOX)],
        ),
        439,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[NAME, "Test Dusk Fall", "Test Other Return", "Test Call Fox"],
    );
    sc
}
fn kill(s: &mut Script, name: &str) {
    s.cast(NAME).target(name).pay().pass_all();
    s.cast("Test Dusk Fall").target(name).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn cr_400_7j_follows_the_return_to_its_new_battlefield_id() {
    let mut sc = setup();
    let old = sc.card(A, Battlefield, ELF);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("tapped") && text.contains("attached to it"),
        "{text}"
    );
    kill(&mut s, ELF);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all();
        let new = g.find(A, Battlefield, ELF).unwrap();
        let aura = g.find(A, Battlefield, "Test Ghost Mask").unwrap();
        assert_ne!(new, old);
        assert!(g.st.object(new).tapped);
        assert_eq!(g.st.object(aura).attached_to, Some(new));
        assert_eq!(chars(&g.st, new).power, Some(3));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_400_7_another_effect_returning_the_card_does_not_supply_a_host() {
    let mut sc = setup();
    sc.card(A, Battlefield, ELF);
    let mut s = Script::new(sc.build());
    kill(&mut s, ELF);
    s.cast("Test Other Return")
        .target(ELF)
        .pay()
        .pass_all()
        .pass_all();
    let id = s.find(A, Battlefield, ELF).unwrap();
    assert!(!s.st.object(id).tapped);
    assert_eq!(chars(&s.st, id).power, Some(2));
    assert!(s.find(A, Battlefield, "Test Ghost Mask").is_none());
}
#[test]
fn cr_111_8_a_token_cannot_come_back_and_receives_no_aura() {
    let mut s = Script::new(setup().build());
    s.cast("Test Call Fox").pay().pass_all();
    kill(&mut s, "Test Dusk Fox");
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.zones.battlefield.is_empty());
}
#[test]
fn wrong_host_and_nonadjacent_instructions_stay_blocked() {
    for invalid in [
        SPELL.replace(
            "AttachedTo$ TriggeredNewCardLKICopy",
            "AttachedTo$ TriggeredCard",
        ),
        SPELL.replace(
            "Destination$ Battlefield | Defined$",
            "Destination$ Hand | Defined$",
        ),
        SPELL.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        SPELL.replace(
            "SubAbility$ Wear",
            "SubAbility$ Gain\nSVar:Gain:DB$ GainLife | LifeAmount$ 1 | SubAbility$ Wear",
        ),
    ] {
        let lib = card_db::forge::Library::build(
            &[("test".into(), invalid.clone())],
            &[("test_mask".into(), ROLE.into())],
            None,
        );
        assert!(!lib.blocked.is_empty(), "{invalid}");
    }
}

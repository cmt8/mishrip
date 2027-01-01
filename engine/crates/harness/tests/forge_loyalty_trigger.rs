//! D-2154. See docs/rules-notes/d2154-loyalty-trigger.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mist Trainer";
const TRAINER: &str = "Name:Test Mist Trainer\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:2\n\
 T:Mode$ AbilityCast | ValidActivatingPlayer$ You | ValidSA$ Activated.Loyalty | TriggerZones$ Battlefield | Execute$ Fox | TriggerDescription$ Text.\n\
 SVar:Fox:DB$ Token | TokenScript$ test_mist_guard\n\
 A:AB$ PumpAll | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | ValidCards$ Creature.YouCtrl | NumAtt$ +1 | KW$ Haste | SpellDescription$ Text.\nOracle:Text.";
const FOX: (&str, &str) = (
    "test_mist_guard",
    "Name:Test Mist Guard\nManaCost:no cost\nTypes:Creature Fox\nPT:1/1\nColors:white\nOracle:",
);
const WELL: &str = "Name:Test Mist Well\nManaCost:1\nTypes:Legendary Planeswalker Jace\nLoyalty:3\n\
 A:AB$ Mana | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | Produced$ C | Amount$ 2 | SpellDescription$ Text.\nOracle:[0]: Add {C}{C}.";
const SWORD: &str = "Name:Test Mist Blade\nManaCost:0\nTypes:Artifact\nA:AB$ Draw | Cost$ AddCounter<1/CHARGE> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Mist Reply\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
fn setup(trainer: &str, p: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[trainer, WELL, SWORD, ECHO], &[FOX]),
        2154,
    );
    sc.turn(p, Step::PrecombatMain);
    for owner in [A, B] {
        sc.library(owner, "Forest", 8);
    }
    let source = sc.card(A, Battlefield, NAME);
    sc.counters(source, CounterKind::LOYALTY, 2);
    let other = sc.card(p, Battlefield, "Test Mist Well");
    sc.counters(other, CounterKind::LOYALTY, 3);
    sc.card(p, Battlefield, "Test Mist Blade");
    sc.card(p, Hand, "Test Mist Reply");
    let text = rules_text(sc.st.card_def(source)).join(" ");
    assert!(
        text.contains("Whenever you activate a loyalty ability"),
        "{text}"
    );
    sc
}
#[test]
fn cr_603_3_token_is_created_before_the_loyalty_pump() {
    let mut s = Script::new(setup(TRAINER, A).build());
    s.activate(NAME);
    assert_eq!(s.st.stack.len(), 2);
    let mut t = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut t] {
        g.pass_all();
        let token = g.find(A, Battlefield, "Test Mist Guard").unwrap();
        assert!(!chars(&g.st, token).has(Keyword::Haste));
        g.pass_all();
        assert!(chars(&g.st, token).has(Keyword::Haste));
    }
    assert_eq!(s.st.state_hash(), t.st.state_hash());
}
#[test]
fn cr_704_3_last_loyalty_does_not_stop_the_trigger() {
    let card = TRAINER.replace("AddCounter<1/LOYALTY>", "SubCounter<2/LOYALTY>");
    let mut s = Script::new(setup(&card, A).build());
    s.activate(NAME);
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all().pass_all();
    let id = s.find(A, Battlefield, "Test Mist Guard").unwrap();
    assert!(chars(&s.st, id).has(Keyword::Haste));
}
#[test]
fn cr_605_1a_zero_mana_activation_is_loyalty_but_copying_it_does_not_retrigger() {
    let mut s = Script::new(setup(TRAINER, A).build());
    s.activate("Test Mist Blade");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().activate("Test Mist Well");
    assert_eq!(s.st.stack.len(), 2);
    let original = s.st.stack[0].id;
    s.cast("Test Mist Reply").target_object(original).pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert_eq!(
        s.st.objects
            .values()
            .filter(|o| o.is_token && o.zone == Battlefield)
            .count(),
        1
    );
}
#[test]
fn opposing_players_do_not_trigger_the_reward() {
    let mut s = Script::new(setup(TRAINER, B).build());
    s.activate("Test Mist Well");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Mist Guard").is_none());
}
#[test]
fn reject_other_players_and_ability_filters() {
    for bad in [
        TRAINER.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        TRAINER.replace("Activated.Loyalty", "Activated.Loyalty+Planeswalker"),
        TRAINER.replace(
            "Activated.Loyalty",
            "Activated.Loyalty | ValidCard$ Card.Self",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

//! D-2181. See docs/rules-notes/d2181-graveyard-target-damage.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, Response, layers::controller_of, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Ember Call";
const SPELL: &str = "Name:Test Ember Call\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChooseCard | TargetMin$ 0 | TargetMax$ All | ValidTgts$ Creature,Planeswalker | TgtZone$ Graveyard | SubAbility$ Burn | SpellDescription$ Text.\n\
 SVar:All:Count$ValidGraveyard Creature,Planeswalker\n\
 SVar:Burn:DB$ DealDamage | Defined$ You | NumDmg$ Total | SubAbility$ Call\n\
 SVar:Total:Targeted$CardManaCost\n\
 SVar:Call:DB$ ChangeZone | Defined$ Targeted | GainControl$ True | Origin$ Graveyard | Destination$ Battlefield\nOracle:Put those cards onto the battlefield under your control.";
const CAT: &str = "Name:Test Ember Cat\nManaCost:X G\nTypes:Creature Cat\nPT:1/2\nOracle:";
const FOX: &str = "Name:Test Ember Fox\nManaCost:2 R\nTypes:Creature Fox\nPT:3/1\nOracle:";
const MAGE: &str =
    "Name:Test Ember Mage\nManaCost:3 U\nTypes:Legendary Planeswalker Jace\nLoyalty:3\nOracle:";
const SHIELD: &str = "Name:Test Ember Guard\nManaCost:2 B\nTypes:Creature Bird\nPT:2/2\n\
 R:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | ValidLoseReason$ LifeReachedZero | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Ember Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, CAT, FOX, MAGE, SHIELD, REMOVE], &[]),
        2181,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(A, Hand, &[NAME, "Test Ember Wind"]);
    sc.life(A, 10);
    sc
}
#[test]
fn cr_608_2b_only_surviving_targets_contribute_to_damage_and_return() {
    let mut sc = scene();
    let cat = sc.card(B, Graveyard, "Test Ember Cat");
    let fox = sc.card(B, Graveyard, "Test Ember Fox");
    let mage = sc.card(C, Graveyard, "Test Ember Mage");
    sc.card(A, Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("any number of target creature and/or planeswalker cards")
            && text.contains("total mana value"),
        "{text}"
    );
    s.cast(NAME);
    let picks = [cat, fox, mage]
        .iter()
        .map(|id| {
            s.options()
                .iter()
                .position(|o| {
                    *o == engine_core::OptionDesc::Target {
                        target: engine_core::stack::Target::Object(*id),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(picks));
    s.pay();
    s.cast("Test Ember Wind").target_object(fox).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.player(A).life, 5);
        assert!(g.find(B, Exile, "Test Ember Fox").is_some());
        for (owner, n) in [(B, "Test Ember Cat"), (C, "Test Ember Mage")] {
            assert_eq!(
                controller_of(&g.st, g.find(owner, Battlefield, n).unwrap()),
                A
            );
        }
        assert!(g.find(A, Graveyard, "Forest").is_some());
    }
}
#[test]
fn cr_704_4_entry_protection_can_keep_the_player_in_the_game() {
    let mut sc = scene();
    sc.life(A, 1);
    let guard = sc.card(B, Graveyard, "Test Ember Guard");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(guard).pay().pass_all();
    assert_eq!(s.st.player(A).life, -2);
    assert!(s.st.in_game(A));
    assert!(s.find(B, Battlefield, "Test Ember Guard").is_some());
}
#[test]
fn cr_601_2c_empty_or_invalidated_groups_deal_no_damage() {
    for chosen in [true, false] {
        let mut sc = scene();
        let cat = sc.card(B, Graveyard, "Test Ember Cat");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        if chosen {
            s.target_object(cat).pay();
            s.cast("Test Ember Wind").target_object(cat).pass_all();
        } else {
            s.respond(Response::Pick(vec![])).pay();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, 10);
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn unsupported_filters_and_inconsistent_steps_remain_blocked() {
    for (a, b) in [
        (
            "ValidGraveyard Creature,Planeswalker",
            "ValidGraveyard Creature",
        ),
        ("CardManaCost", "CardPower"),
        ("Defined$ You", "Defined$ Opponent"),
        ("GainControl$ True", "GainControl$ False"),
        ("TargetMin$ 0", "TargetMin$ 1"),
        (
            "Destination$ Battlefield",
            "Destination$ Battlefield | Tapped$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&SPELL.replace(a, b)).is_empty(), "{b}");
    }
}

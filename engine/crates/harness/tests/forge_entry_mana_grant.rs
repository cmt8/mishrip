//! D-1861. A return effect sets types and grants a mana ability on entry.
use card_model::{CardType, Keyword, ManaType, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RETURN: &str = "Name:Test Collector\nManaCost:3\nTypes:Artifact Creature Elf Treasure\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.OppCtrl+!token | TriggerZones$ Battlefield | Execute$ Return | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Return:AB$ ChangeZone | Cost$ 1 | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | Tapped$ True | StaticEffect$ Shape\n\
SVar:Shape:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Artifact & Treasure | RemoveCardTypes$ True | AddAbility$ Gem\n\
SVar:Gem:AB$ Mana | Cost$ T Sac<1/CARDNAME/this artifact> | Produced$ Any | SpellDescription$ Text.\n\
Oracle:Whenever a nontoken creature an opponent controls dies, you may pay {1}. If you do, return that card to the battlefield tapped under your control. It is a Treasure artifact.";
const EXILE: &str = "Name:Test Remove\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Exile target creature card from a graveyard.";
const BIRD: &str = "Name:Test Clock Bird\nManaCost:2\nTypes:Artifact Creature Food Bird\nPT:1/1\nK:Flying\nOracle:Flying";
const KILL: &str = "Name:Test Crush\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const UNTAP: &str = "Name:Test Polish\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Untap target artifact.";
const WATCH: &str = "Name:Test Ledger\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Artifact.Treasure+YouCtrl | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
fn scene(owner: PlayerId) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[RETURN, BIRD, KILL, UNTAP, WATCH, EXILE], &[]),
        1861,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    let collector = sc.card(A, Battlefield, "Test Collector");
    sc.cards(A, Battlefield, &["Test Ledger", "Island"]);
    sc.cards(
        A,
        Hand,
        &["Test Crush", "Test Crush", "Test Polish", "Test Remove"],
    );
    let bird = sc.card(owner, Battlefield, "Test Clock Bird");
    sc.turn(A, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(collector)).join(" ");
    assert!(
        text.contains("Treasure") && text.contains("one mana of any color"),
        "{text}"
    );
    s.cast("Test Crush").target_object(bird).pay().pass_all();
    s
}

#[test]
fn cr_611_2e_entering_treasure_has_the_grant_and_keeps_its_own_abilities() {
    let mut s = scene(B);
    s.cast("Test Crush")
        .target("Test Collector")
        .pay()
        .pass_all()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
        let card = g.find(B, Battlefield, "Test Clock Bird").unwrap();
        assert!(g.st.object(card).tapped);
        let c = chars(&g.st, card);
        assert_eq!(c.controller, A);
        assert!(c.is(CardType::Artifact) && !c.is(CardType::Creature));
        assert!(c.has_subtype("Treasure") && !c.has_subtype("Food") && !c.has_subtype("Bird"));
        assert!(c.has(Keyword::Flying));
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(!g.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..}if *source==card)));
        g.cast("Test Polish").target_object(card).pay().pass_all();
        for color in [
            ManaType::White,
            ManaType::Blue,
            ManaType::Black,
            ManaType::Red,
            ManaType::Green,
        ] {
            assert!(g.has(|_,o|matches!(o,OptionDesc::TapForMana{source,mana,..}if *source==card&&*mana==color)));
        }
        g.tap("Test Clock Bird", ManaType::Green);
        assert!(g.find(B, Graveyard, "Test Clock Bird").is_some());
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_603_6_own_creature_and_decline_leave_cards_in_their_owners_graveyards() {
    for owner in [A, B] {
        let mut s = scene(owner);
        if owner == B {
            s.pass_all()
                .pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert!(s.st.stack.is_empty());
        assert!(s.find(owner, Graveyard, "Test Clock Bird").is_some());
    }
}

#[test]
fn unsupported_entry_grants_stay_blocked() {
    for bad in [
        RETURN.replace("AddAbility$ Gem", "AddAbility$ Missing"),
        RETURN.replace(
            "AddAbility$ Gem",
            "RemoveAllAbilities$ True | AddAbility$ Gem",
        ),
        RETURN.replace(
            "Mana | Cost$ T Sac<1/CARDNAME/this artifact> | Produced$ Any",
            "Draw | Cost$ T | NumCards$ 1",
        ),
        RETURN.replace("Artifact & Treasure", "Artifact & Elf"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_400_7_exiling_the_card_in_response_prevents_the_return() {
    let mut s = scene(B);
    s.cast("Test Remove")
        .target("Test Clock Bird")
        .pay()
        .pass_all()
        .pass_all();
    if s.has(|_, o| *o == OptionDesc::Accept) {
        s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
    }
    assert!(s.find(B, Exile, "Test Clock Bird").is_some());
    assert!(s.st.stack.is_empty());
}

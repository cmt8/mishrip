//! D-578. See docs/rules-notes/d578-target-linked.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Echo Lens";
const LENS: &str = "Name:Test Echo Lens\nManaCost:0\nTypes:Artifact\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Creature+!token+OppCtrl | ReplaceWith$ File | Description$ Text.\n\
SVar:File:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | SubAbility$ Mend\n\
SVar:Mend:DB$ GainLife | LifeAmount$ 2\n\
A:AB$ ChangeZone | Cost$ T | ValidTgts$ Creature.ExiledWithSource | TgtZone$ Exile | Tapped$ True | WithCountersType$ P1P1 | WithCountersAmount$ 2 | GainControl$ True | Origin$ Exile | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Put the card onto the battlefield tapped under your control.";
const RIDER: &str = "Name:Test Dawn Rider\nManaCost:3 G\nTypes:Creature Elf\nPT:3/3\nOracle:";
const DROP: &str = "Name:Test Dusk Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const WASH: &str = "Name:Test Flooding\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Echo Spring\nManaCost:1\nTypes:Enchantment\n\
R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Gain | Description$ Text.\n\
SVar:Gain:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ X\nSVar:X:ReplaceCount$LifeGained/Twice\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LENS, RIDER, DROP, WASH, DOUBLE, WAKE], &[]),
        578,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &["Test Dusk Fall", "Test Dusk Fall", "Test Flooding"],
    );
    sc
}
#[test]
fn cr_607_2b_only_the_linked_creature_and_the_activation_survives_source_loss() {
    let mut sc = scene();
    let lens = sc.card(A, Battlefield, NAME);
    let rider = sc.card(B, Battlefield, "Test Dawn Rider");
    let other = sc.card(B, Exile, "Test Dawn Rider");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(lens)).join(" ");
    assert!(
        words.contains("exile it and you gain 2 life")
            && words.contains("target creature card exiled with this"),
        "{words}"
    );
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==lens)));
    s.cast("Test Dusk Fall")
        .target_object(rider)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    let exiled = *s.st.zones.exile.iter().find(|&&id| id != other).unwrap();
    s.activate(NAME);
    assert_eq!(s.options().len(), 1);
    s.target_object(exiled)
        .pay()
        .cast("Test Dusk Fall")
        .target_object(lens)
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let id = g.st.zones.battlefield[0];
        let c = chars(&g.st, id);
        assert_eq!(c.controller, A);
        assert_eq!(g.st.object(id).owner, B);
        assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 2);
        assert_eq!(c.power, Some(5));
        assert!(g.st.object(id).tapped);
        assert_eq!(g.st.zones.exile, [other]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_614_6_life_gain_is_replaceable_even_if_all_sources_leave_together() {
    let mut sc = scene();
    sc.cards(
        A,
        Battlefield,
        &[NAME, "Test Echo Spring", "Test Dawn Rider"],
    );
    sc.cards(B, Battlefield, &["Test Dawn Rider", "Test Dawn Rider"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Flooding").pay().pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(s.st.player(A).life, 48);
    assert_eq!(s.st.player(B).life, 40);
    assert!(s.find(A, Graveyard, "Test Dawn Rider").is_some());
}
#[test]
fn unsupported_origins_life_recipients_and_exile_filters_are_blocked() {
    for bad in [
        LENS.replace("LifeAmount$ 2", "LifeAmount$ 2 | Defined$ Opponent"),
        LENS.replace("Creature.ExiledWithSource", "Card.ExiledWithSource"),
        LENS.replace("TgtZone$ Exile", "TgtZone$ Graveyard"),
        LENS.replace(" | SubAbility$ Mend", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
const WAKE: &str = "Name:Test Echo Awakening\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Artifact | Types$ Creature | Power$ 3 | Toughness$ 3 | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn cr_607_2b_an_animated_artifact_is_not_a_creature_card_in_exile() {
    let mut sc = scene();
    let own = sc.card(A, Battlefield, NAME);
    let other = sc.card(B, Battlefield, NAME);
    sc.card(A, Hand, "Test Echo Awakening");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Awakening")
        .target_object(other)
        .pay()
        .pass_all()
        .cast("Test Dusk Fall")
        .target_object(other)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert!(s.find(B, Exile, NAME).is_some());
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==own)));
}
#[test]
fn cr_616_1_only_the_chosen_replacement_links_the_card() {
    let mut sc = scene();
    let first = sc.card(A, Battlefield, NAME);
    let second = sc.card(A, Battlefield, NAME);
    let rider = sc.card(B, Battlefield, "Test Dawn Rider");
    let mut s = Script::new(sc.build());
    s.cast("Test Dusk Fall")
        .target_object(rider)
        .pay()
        .pass_all();
    assert_eq!(s.who(), B);
    s.pick(
        "second",
        |_, o| matches!(o,OptionDesc::Replacement{source,..}if *source==second),
    );
    assert_eq!(s.st.player(A).life, 42);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==first)));
    assert!(s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==second)));
}

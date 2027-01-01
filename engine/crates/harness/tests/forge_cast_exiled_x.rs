//! D-2148. See docs/rules-notes/d2148-cast-exiled-x.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Unbound Stars";
const SPELL: &str = "Name:Test Unbound Stars\nManaCost:X G\nTypes:Sorcery\n\
 A:SP$ Dig | Defined$ You | DigNum$ X | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Offer | SpellDescription$ Text.\n\
 SVar:Offer:DB$ Play | Controller$ You | Valid$ Card.IsRemembered+YouOwn | ValidZone$ Exile | ValidSA$ Instant.cmcLEX,Sorcery.cmcLEX | WithoutManaCost$ True | Amount$ All | Optional$ True | SubAbility$ Bury\n\
 SVar:Bury:DB$ ChangeZoneAll | Origin$ Exile | Destination$ Graveyard | ChangeType$ Card.IsRemembered+YouOwn | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$xPaid\nOracle:Text.";
const QUICK: &str =
    "Name:Test Meteor Arc\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const SLOW: &str = "Name:Test Meteor Trail\nManaCost:3\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const HEAVY: &str = "Name:Test Meteor Storm\nManaCost:6\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 6\nOracle:Text.";
const BIRD: &str = "Name:Test Meteor Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nAlternateMode:Adventure\nOracle:\n\nALTERNATE\n\nName:Test Meteor Flight\nManaCost:2\nTypes:Instant Adventure\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const RUST: &str = "Name:Test Meteoric Rust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Text.";
const ASH: &str = "Name:Test Meteor Dust\nManaCost:1\nTypes:Artifact\nR:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Ash | Description$ Text.\nSVar:Ash:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn offer(x: u32, top: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, QUICK, SLOW, HEAVY, BIRD, RUST, ASH], &[]),
        2148,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Island", 5);
    sc.cards(A, Battlefield, &["Forest"; 6]);
    sc.card(A, Exile, "Test Meteor Arc");
    sc.cards(A, Library, top);
    let spell = sc.card(A, Hand, NAME);
    let words = rules_text(sc.st.card_def(spell)).join(" ");
    assert!(
        words.contains("mana value X or less") && words.contains("remaining cards"),
        "{words}"
    );
    let mut s = Script::new(sc.build());
    s.cast(NAME).x(x).pay().pass_all();
    s
}
fn choose(s: &mut Script, name: &str) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.pick(
        name,
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    )
    .pay();
}
#[test]
fn cr_608_2g_repeated_free_casts_each_check_x_and_resolve_last_first() {
    let mut s = offer(
        3,
        &["Test Meteor Arc", "Test Meteor Trail", "Test Meteor Storm"],
    );
    assert_eq!(s.options().len(), 2);
    choose(&mut s, "Test Meteor Trail");
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        assert_eq!(g.options().len(), 1);
        choose(g, "Test Meteor Arc");
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(g.st.zones.exile.len(), 1);
        assert!(g.find(A, Graveyard, "Test Meteor Storm").is_some());
        assert!(g.find(A, Graveyard, NAME).is_some());
        assert!(g.find(A, Graveyard, "Test Meteor Trail").is_none());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 41);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn cr_601_3e_choose_an_adventure_but_not_its_creature_or_an_illegal_spell() {
    let mut s = offer(2, &["Test Meteor Bird", "Test Meteoric Rust"]);
    assert!(matches!(
        s.options(),
        [OptionDesc::CastFace { face: 1, .. }]
    ));
    s.cast_face("Test Meteor Flight").pay();
    assert!(s.find(A, Graveyard, "Test Meteoric Rust").is_some());
    s.pass_all();
    assert_eq!(s.st.player(A).life, 44);
    assert!(s.find(A, Exile, "Test Meteor Bird").is_some());
}
#[test]
fn cr_404_3_declined_disallowed_and_replaced_cards_are_not_cast() {
    let mut s = offer(
        4,
        &[
            "Forest",
            "Test Meteor Dust",
            "Test Meteor Arc",
            "Test Meteor Storm",
        ],
    );
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Order(vec![2, 0, 1]));
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Exile, "Test Meteor Dust").is_some());
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(s.st.zones.list(Graveyard, A).len(), 4);
    assert!(s.find(A, Graveyard, "Test Meteor Arc").is_some());
}
#[test]
fn cr_107_3b_a_free_spells_own_x_is_zero_and_zero_exiles_nothing() {
    for n in [0, 1] {
        let mut s = offer(n, &["Forest", NAME]);
        if n == 1 {
            choose(&mut s, NAME);
            assert_eq!(s.st.stack[0].x, 0);
            s.pass_all();
        }
        assert_eq!(s.st.zones.list(Library, A).len(), 2 - n as usize);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn refuse_other_zones_or_different_limits() {
    for bad in [
        SPELL.replace("Instant.cmcLEX", "Instant.cmcLTX"),
        SPELL.replace("Sorcery.cmcLEX", "Creature.cmcLEX"),
        SPELL.replace("Defined$ You", "Defined$ Opponent"),
        SPELL.replace(
            "ChangeType$ Card.IsRemembered+YouOwn",
            "ChangeType$ Card.YouOwn",
        ),
        SPELL.replace("ValidZone$ Exile", "ValidZone$ Graveyard"),
        SPELL.replace("Origin$ Exile", "Origin$ Command"),
        SPELL.replace("Controller$ You", "Controller$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

//! D-1776. One announced X for the price, mill and spell ceiling.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Battle Memories";
const WAVE: &str = "Name:Test Battle Memories\nManaCost:X G\nTypes:Sorcery\n\
A:SP$ Amass | Type$ Zombie | Num$ X | SubAbility$ Bury | SpellDescription$ Text.\n\
SVar:Bury:DB$ Mill | NumCards$ X | RememberMilled$ True | SubAbility$ Offer\n\
SVar:Offer:DB$ Play | Controller$ You | Valid$ Card.IsRemembered | ValidZone$ Graveyard | ValidSA$ Spell.Instant+cmcLEX,Spell.Sorcery+cmcLEX | WithoutManaCost$ True | Optional$ True | Amount$ 1 | SubAbility$ Clean\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\n\
K:Flashback:G ExileFromGrave<X/Card>\nSVar:X:Count$xPaid\nOracle:Text.";
const CREW: (&str, &str) = (
    "b_0_0_zombie_army",
    "Name:Test Ash Crew\nManaCost:no cost\nColors:black\nTypes:Creature Zombie Army\nPT:0/0\nOracle:",
);
const BIRD: &str = "Name:Test Hale Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const GAIN: &str =
    "Name:Test Recovery\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const LARGE: &str =
    "Name:Test Rest\nManaCost:3\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
const MODAL: &str = "Name:Test Tiny Rat\nManaCost:4\nTypes:Creature Rat\nPT:3/3\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Bandage\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const BANISH: &str = "Name:Test Waste Mist\nManaCost:2\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Gone | Description$ Text.\n\
SVar:Gone:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WAVE, GAIN, LARGE, BIRD, MODAL, BANISH], &[CREW]),
        1776,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Forest");
    sc.library(B, "Island", 6);
    sc
}
fn reload(s: &mut Script) {
    let h = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(h, s.st.state_hash());
}
#[test]
fn cr_107_3b_exile_bound_excludes_the_spell_and_all_other_graveyards() {
    let mut sc = scene();
    sc.cards(A, Graveyard, &[NAME, "Test Recovery", "Forest"]);
    sc.card(B, Graveyard, "Test Hale Bird");
    sc.cards(A, Library, &["Test Rest", "Test Recovery"]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Graveyard, NAME).unwrap())).join(" ");
    assert!(
        words.contains("Flashback")
            && words.contains("X cards from your graveyard")
            && words.contains("mana value X or less"),
        "{words}"
    );
    s.cast_with(NAME);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    s.x(2).pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    assert_eq!(s.options().len(), 2);
    reload(&mut s);
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.st.zones.list(Exile, A).len(), 2);
    assert_eq!(s.st.stack.last().unwrap().x, 2);
    s.pass_all().keep_graveyard_order();
    let army = s.find(A, Battlefield, "Test Ash Crew").unwrap();
    assert_eq!(s.st.object(army).counters_of(CounterKind::PlusOne), 2);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.options().len(), 1);
    assert!(s.find(A, Graveyard, "Test Rest").is_some());
    reload(&mut s);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Exile, NAME).is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(s.find(A, Graveyard, "Test Recovery").is_some());
}
#[test]
fn cr_601_3e_and_701_17c_milled_public_destination_and_proposed_face() {
    for replacement in [true, false] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
        sc.card(A, Hand, NAME);
        sc.card(A, Graveyard, "Test Recovery");
        sc.cards(A, Library, &["Test Hale Bird", "Test Tiny Rat"]);
        if replacement {
            sc.card(B, Battlefield, "Test Waste Mist");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(2).pay().pass_all().keep_graveyard_order();
        assert!(matches!(
            s.options(),
            [OptionDesc::CastFace { face: 1, .. }]
        ));
        assert!(
            s.find(
                A,
                if replacement { Exile } else { Graveyard },
                "Test Tiny Rat"
            )
            .is_some()
        );
        s.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(s.st.player(A).life, 42);
    }
}
#[test]
fn zero_is_legal_and_milled_spells_can_be_declined() {
    for n in [0, 2] {
        let mut sc = scene();
        sc.card(A, Graveyard, NAME);
        sc.cards(A, Graveyard, &vec!["Forest"; n as usize]);
        sc.cards(A, Library, &["Test Recovery", "Test Recovery"]);
        let mut s = Script::new(sc.build());
        s.cast_with(NAME).x(n).pay();
        if n == 2 {
            s.respond(Response::Pick(vec![0, 1]));
        }
        s.pass_all().keep_graveyard_order();
        if n == 2 {
            assert_eq!(s.options().len(), 2);
            s.respond(Response::Pick(Vec::new()));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Exile, NAME).is_some());
        assert!(!s.can_cast("Test Recovery"));
        assert_eq!(s.st.zones.list(Library, A).len(), 2 - n as usize);
    }
}
#[test]
fn a_filtered_flashback_price_only_counts_other_cards_of_the_color() {
    let gain = "Name:Test Ancient Remedy\nManaCost:X U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nK:Flashback:U ExileFromGrave<X/Card.Blue+Other>\nOracle:Text.";
    let blue = "Name:Test Blue Kite\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[gain, blue, BIRD], &[]),
        1716,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Island");
    sc.cards(
        A,
        Graveyard,
        &["Test Ancient Remedy", "Test Blue Kite", "Test Hale Bird"],
    );
    sc.card(B, Graveyard, "Test Blue Kite");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Ancient Remedy");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
    s.x(1).pay();
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.player(A).life, 41);
    assert!(s.find(A, Exile, "Test Blue Kite").is_some());
    assert!(s.find(A, Exile, "Test Ancient Remedy").is_some());
    assert!(s.find(A, Graveyard, "Test Hale Bird").is_some());
}
#[test]
fn reject_disjoint_and_unbound_variables() {
    for bad in [
        WAVE.replace("ManaCost:X G", "ManaCost:G"),
        WAVE.replace("Count$xPaid", "Count$Valid Creature"),
        WAVE.replace("Spell.Sorcery+cmcLEX", "Spell.Sorcery+cmcLE3"),
        WAVE.replace("ExileFromGrave<X/Card>", "ExileFromHand<X/Card>"),
        WAVE.replace("RememberMilled$ True", "RememberMilled$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

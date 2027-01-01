//! D-1673. A reference mana value shared by one batch of exiled cards.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Tower Auction";
const TOWER:&str="Name:Test Tower Auction\nManaCost:3\nTypes:Enchantment
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Reveal | TriggerDescription$ Test the top cards.
SVar:Reveal:DB$ Dig | Defined$ Player | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Allow
SVar:Allow:DB$ Effect | StaticAbilities$ Access | RememberObjects$ RememberedCard | SetChosenNumber$ Count$ValidExile Card.YouOwn+IsRemembered$CardManaCost | ForgetOnMoved$ Exile | SubAbility$ End
SVar:Access:Mode$ Continuous | AffectedZone$ Exile | MayPlay$ True | Affected$ Card.IsRemembered+YouOwn,Card.IsRemembered+cmcLTX | MayPlayWithoutManaCost$ True | EffectZone$ Command | Description$ Text.
SVar:X:Count$ChosenNumber
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:At the beginning of your upkeep, each player exiles a card. Until end of turn, you may play your card and those with lower mana value without paying their mana costs.";
const HIGH: &str = "Name:Test High Air\nManaCost:2 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LOW: &str = "Name:Test Low Air\nManaCost:1 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const PEER: &str = "Name:Test Outer Air\nManaCost:2 G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CROSS: &str = "Name:Test Giant Gull\nManaCost:6 U\nTypes:Creature Bird\nPT:4/4\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Roost\nManaCost:no cost\nTypes:Land\nOracle:";
const SPLIT: &str = "Name:Test Page\nManaCost:U\nTypes:Instant\nAlternateMode:Split\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.\n\nALTERNATE\n\nName:Test Book\nManaCost:2 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const PAGES: &str = "Test Page // Test Book";
const X: &str = "Name:Test Mist Count\nManaCost:X G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
fn setup(own: Option<&str>, other: [&str; 2]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TOWER, HIGH, LOW, PEER, CROSS, SPLIT, X], &[]),
        1673,
    );
    sc.turn(C, Step::End);
    for (p, top) in [(A, own), (B, Some(other[0])), (C, Some(other[1]))] {
        if let Some(name) = top {
            sc.library(p, "Forest", 9);
            sc.card(p, Library, name);
        }
    }
    let source = sc.card(A, Battlefield, NAME);
    sc.card(C, Exile, "Test Low Air");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    for phrase in ["each player exiles", "lesser mana value", "this turn"] {
        assert!(text.to_lowercase().contains(phrase), "{text}");
    }
    s.pass_all();
    assert_eq!(s.st.turn.active, A);
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 3 + usize::from(own.is_some()));
    s
}
fn main_step(s: &mut Script) {
    for _ in 0..30 {
        if s.st.turn.step == Step::PrecombatMain {
            return;
        }
        s.pass_all();
    }
    panic!("missing main phase")
}
#[test]
fn only_this_batch_and_only_less_than_the_fixed_comparison() {
    let mut s = setup(Some("Test High Air"), ["Test Low Air", "Test Outer Air"]);
    let unrelated = s.st.zones.exile[0];
    assert!(s.can_cast_with("Test High Air"));
    assert!(s.can_cast_with("Test Low Air"));
    assert!(!s.can_cast_with("Test Outer Air"));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==unrelated)));
    assert!(!s.can_cast("Test Low Air"));
    s.cast_with("Test High Air").pass_all();
    assert!(s.find(A, Graveyard, "Test High Air").is_some());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut restored] {
        game.cast_with("Test Low Air").pass_all();
        assert!(game.find(B, Graveyard, "Test Low Air").is_some());
        assert_eq!(game.st.player(A).life, 45);
        assert!(!game.can_cast_with("Test Low Air"));
        assert!(!game.can_cast_with("Test Outer Air"));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn an_empty_library_does_not_supply_a_reference_card() {
    let s = setup(None, ["Test Low Air", "Test High Air"]);
    assert!(!s.can_cast_with("Test High Air") && !s.can_cast_with("Test Low Air"));
}
#[test]
fn a_land_has_zero_mana_value_but_retains_its_own_play_permission() {
    let mut s = setup(Some("Plains"), ["Island", "Test Low Air"]);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    main_step(&mut s);
    let own = s.find(A, Exile, "Plains").unwrap();
    let theirs = s.find(B, Exile, "Island").unwrap();
    assert!(!s.options().contains(&OptionDesc::PlayLand { card: theirs }));
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: own });
    assert!(s.find(A, Battlefield, "Plains").is_some());
    assert!(!s.can_cast_with("Test Low Air"));
}
#[test]
fn proposed_faces_use_their_own_mana_values_and_land_limits() {
    let mut s = setup(Some("Test High Air"), ["Test Giant Gull", PAGES]);
    assert!(s.can_cast_with("Test Page"));
    assert!(!s.can_cast_with("Test Book"));
    main_step(&mut s);
    assert!(!s.can_cast_with("Test Giant Gull"));
    s.play_face("Test Roost");
    let roost = s.find(B, Battlefield, "Test Roost").unwrap();
    assert_eq!(engine_core::layers::chars(&s.st, roost).controller, A);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
}
#[test]
fn a_split_reference_uses_both_halves_and_free_x_is_zero() {
    let mut s = setup(Some(PAGES), ["Test High Air", "Test Mist Count"]);
    assert!(s.can_cast_with("Test High Air"));
    s.cast_with("Test Page").pass_all();
    assert!(s.can_cast_with("Test High Air"));
    s.cast_with("Test Mist Count");
    assert_eq!(s.st.stack.last().unwrap().x, 0);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}
#[test]
fn only_the_controller_can_use_the_permission_and_it_expires_at_cleanup() {
    let mut s = setup(Some("Test High Air"), ["Test Low Air", "Test Outer Air"]);
    s.pass();
    assert_eq!(s.who(), B);
    assert!(!s.can_cast_with("Test Low Air"));
    for _ in 0..100 {
        if s.st.turn.active == B && s.who() == A {
            assert!(!s.can_cast_with("Test Low Air") && !s.can_cast_with("Test High Air"));
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    panic!("missing later turn");
}
#[test]
fn reject_unbound_numbers_wrong_groups_and_mixed_prices() {
    for (from, to) in [
        ("DigNum$ 1", "DigNum$ 2"),
        ("Defined$ Player", "Defined$ Opponent"),
        ("ValidExile", "ValidGraveyard"),
        ("Count$ChosenNumber", "Count$xPaid"),
        ("cmcLTX", "cmcLEX"),
        ("MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 1"),
        ("RememberedCard", "Targeted"),
        ("ForgetOnMoved$ Exile", "ExileOnMoved$ Exile"),
        ("DB$ Effect", "DB$ Effect | Duration$ Permanent"),
    ] {
        assert!(
            !forge_test_blockers(&TOWER.replace(from, to)).is_empty(),
            "{from} to {to}"
        );
    }
}

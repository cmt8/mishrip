//! D-2429. Keep flash timing local to the library permission that grants it.
use card_model::CardType;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    client::Seat,
    layers::chars,
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SCOPE: &str = "Name:Test Beacon Window\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl+nonLand+nonCreature | AffectedZone$ Library | MayPlay$ True | MayPlayWithFlash$ True | Description$ Text.\n\
Oracle:You may look at the top card of your library any time.\\nYou may cast noncreature spells from the top of your library. If you cast a spell this way, you may cast it as though it had flash.";
const SLOW: &str = "Name:Test Beacon Rite\nManaCost:1\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const OTHER: &str = "Name:Test Beacon Gate\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayPlay$ True | Description$ Text.\nOracle:Text.";
const ALT: &str = "Name:Test Beacon Toll\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayPlay$ True | MayPlayAltManaCost$ PayLife<ConvertedManaCost> | Description$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Beacon Seal\nManaCost:1\nTypes:Artifact\n\
S:Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent | OnlySorcerySpeed$ True | Description$ Text.\nOracle:Text.";
const SPIRIT: &str = "Name:Test Beacon Spirit\nManaCost:0\nTypes:Enchantment Creature Spirit\nPT:1/1\nK:Bestow:1\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\n\
Oracle:Bestow {1}\\nEnchanted creature gets +1/+1.";
const BOTH: &str = "Name:Test Beacon Cub\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Beacon Bell\nManaCost:1\nTypes:Artifact\nOracle:";
const CUB: &str = "Name:Test Beacon Pup\nManaCost:0\nTypes:Creature Dog\nPT:2/2\nOracle:";
fn setup(lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCOPE, SLOW, OTHER, ALT, LOCK, SPIRIT, BOTH, CUB], &[]),
        2429,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Beacon Window");
    for _ in 0..lands {
        sc.card(A, Battlefield, "Forest");
    }
    sc.turn(B, Step::PrecombatMain);
    sc
}
fn first(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass();
    assert_eq!(s.who(), A);
    s
}
fn play(s: &mut Script, id: ObjectId) {
    s.pick(
        "cast off the top",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==id),
    );
}
fn offered(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ZoneCast { .. }))
}
fn top(s: &Script) -> Option<ObjectId> {
    assert!(player_view(&s.st, B).players[0].library_top.is_none());
    assert!(
        seat_view(&s.st, Seat::Spectator).players[0]
            .library_top
            .is_none()
    );
    player_view(&s.st, A).players[0]
        .library_top
        .as_ref()
        .map(|o| o.id)
}

// CR 401.5. Check the next card only after the previous cast is
// complete. A second cast may be announced with a nonempty stack.
#[test]
fn a_private_top_permission_repeats_but_never_reaches_the_hand() {
    let mut sc = setup(2);
    sc.card(A, Hand, "Test Beacon Rite");
    let lower = sc.card(A, Library, "Test Beacon Rite");
    let first_card = sc.card(A, Library, "Test Beacon Rite");
    let mut s = first(sc);
    assert_eq!(top(&s), Some(first_card));
    assert!(!s.can_cast("Test Beacon Rite"));
    play(&mut s, first_card);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert!(top(&s).is_none());
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        game.pay();
        assert_eq!(top(game), Some(lower));
        assert_eq!(game.st.stack.len(), 1);
        play(game, lower);
        game.pay();
        assert_eq!(game.st.stack.len(), 2);
        assert!(!offered(game), "land on top");
        game.pass_all().pass_all();
        assert_eq!(game.st.player(A).life, 42);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

// CR 601.3e, 702.103d. Only the Aura proposal is a noncreature.
#[test]
fn a_bestowed_spell_is_a_legal_alternative_but_its_creature_is_not() {
    let mut sc = setup(1);
    let host = sc.card(B, Battlefield, "Test Beacon Pup");
    let spirit = sc.card(A, Library, "Test Beacon Spirit");
    let mut s = first(sc);
    assert!(s.has(|_, o| matches!(o, OptionDesc::ZoneCast { alt: Some(_), .. })));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ZoneCast { alt: None, .. })));
    play(&mut s, spirit);
    s.target_object(host).pay();
    let c = chars(&s.st, s.st.stack[0].id);
    assert!(c.has_subtype("Aura"));
    assert!(!c.is(CardType::Creature));
    s.pass_all();
    assert_eq!(chars(&s.st, host).power, Some(3));
}

#[test]
fn a_modal_card_exposes_only_the_noncreature_face() {
    let mut sc = setup(1);
    let cub = sc.card(A, Library, "Test Beacon Cub");
    let mut s = first(sc);
    assert!(s.has(|_, o| matches!(o, OptionDesc::ZoneCast { face: 1, .. })));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ZoneCast { face: 0, .. })));
    play(&mut s, cub);
    s.pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Beacon Bell").is_some());
}

#[test]
fn neither_another_permission_nor_a_different_cost_inherits_flash() {
    let mut sc = setup(1);
    sc.card(A, Battlefield, "Test Beacon Gate");
    sc.card(A, Library, "Test Beacon Pup");
    let s = first(sc);
    assert!(!s.can_cast("Test Beacon Pup"));
    assert!(!offered(&s));

    let mut sc = setup(0);
    sc.card(A, Battlefield, "Test Beacon Toll");
    sc.card(A, Library, "Test Beacon Rite");
    let s = first(sc);
    assert!(!s.can_cast_with("Test Beacon Rite"));
    assert!(!offered(&s), "normal cost is unaffordable");
}

#[test]
fn an_explicit_prohibition_still_checks_actual_sorcery_timing() {
    let mut sc = setup(1);
    sc.card(B, Battlefield, "Test Beacon Seal");
    sc.card(A, Library, "Test Beacon Rite");
    assert!(!offered(&first(sc)));
}

#[test]
fn other_zones_or_filters_and_missing_visibility_are_not_inferred() {
    for bad in [
        SCOPE.replace("MayPlayWithFlash$ True", "MayPlayWithFlash$ False"),
        SCOPE.replace("nonLand+nonCreature", "nonLand"),
        SCOPE.replace("If you cast a spell this way", "During your turn"),
        SCOPE
            .lines()
            .filter(|l| !l.contains("MayLookAt"))
            .collect::<Vec<_>>()
            .join("\n"),
        SCOPE.replace("AffectedZone$ Library", "AffectedZone$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

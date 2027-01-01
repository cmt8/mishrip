//! D-1729. See docs/rules-notes/d1729-shared-exile.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Glass Cabinet";
const POOL:&str="Name:Test Glass Cabinet
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Load
T:Mode$ LosesGame | TriggerZones$ Battlefield | ValidPlayer$ Player.Opponent | Secondary$ True | Execute$ Load
SVar:Load:DB$ Dig | Defined$ Player | ChangeNum$ All | DestinationZone$ Exile | DigNum$ 1
S:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.ExiledWithSource | EffectZone$ Battlefield | MayPlayPlayer$ ActivePlayer | MayPlayIgnoreColor$ True | MayPlay$ True | MayPlayLimit$ 1
T:Mode$ SpellCast | ValidSA$ Spell.MayPlaySource | ValidCard$ Card | Secondary$ True | TriggerZones$ Battlefield | Execute$ TopUp
T:Mode$ LandPlayed | ValidSA$ SpellAbility.MayPlaySource | ValidCard$ Land | Secondary$ True | TriggerZones$ Battlefield | Execute$ TopUp
SVar:TopUp:DB$ Dig | Defined$ TriggeredCardController | ChangeNum$ All | DestinationZone$ Exile | DigNum$ 2
Oracle:Text.";
const SPARK: &str =
    "Name:Test Red Splash\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const GREY: &str = "Name:Test Gray Splash\nManaCost:C\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 6\nOracle:Text.";
const LAST: &str = "Name:Test Lantern Falls\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 50\nOracle:Text.";
const DROP: &str = "Name:Test Sweeper\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[POOL, SPARK, GREY, LAST, DROP], &[]),
        1729,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Library, "Test Red Splash");
    sc.card(B, Library, "Test Gray Splash");
    sc.card(C, Library, "Island");
    sc.card(A, Hand, NAME);
    sc
}
fn begin(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let existing = s.st.zones.exile.len();
    s.cast(NAME).pay().pass_all().pass_all();
    assert_eq!(s.st.zones.exile.len(), existing + 3);
    s
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_,o|matches!(o,OptionDesc::ZoneCast{card,..}|OptionDesc::ExileChoiceLand{card,..} if *card==id))
}
#[test]
fn cr_609_4b_color_flexibility_is_local_to_the_announced_spell() {
    let mut sc = setup();
    sc.card(B, Battlefield, "Forest");
    sc.card(B, Hand, "Test Red Splash");
    sc.card(B, Library, "Test Gray Splash");
    let mut s = begin(sc);
    let red = s.find(A, Exile, "Test Red Splash").unwrap();
    let grey = s.find(B, Exile, "Test Gray Splash").unwrap();
    let island = s.find(C, Exile, "Island").unwrap();
    assert!(!offered(&s, red));
    s.pass();
    assert!(!offered(&s, red), "not the active player's turn");
    for _ in 0..90 {
        if s.st.turn.active == B
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
        {
            break;
        }
        s.pass();
    }
    assert!(offered(&s, red) && offered(&s, island) && !offered(&s, grey));
    assert!(!s.can_cast("Test Red Splash"));
    s.pick(
        "shared spell",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..}if *card==red),
    )
    .pay();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[1].controller, A);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        let before = g.st.zones.libraries[B.index()].len();
        g.pass_all();
        assert_eq!(g.st.zones.libraries[B.index()].len(), before - 2);
        assert_eq!(g.st.player(B).life, 40);
        g.pass_all();
        assert_eq!(g.st.player(B).life, 44);
        assert!(!offered(g, island));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cr_305_1_playing_a_land_uses_both_limits_and_a_separate_trigger() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Forest");
    let extra = sc.card(A, Hand, "Swamp");
    let other = sc.card(A, Exile, "Island");
    let mut s = begin(sc);
    let words = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        words.contains("loses the game")
            && words.contains("any color")
            && words.contains("plays a card this way"),
        "{words}"
    );
    let island = s.find(C, Exile, "Island").unwrap();
    let spell = s.find(A, Exile, "Test Red Splash").unwrap();
    assert!(offered(&s, island) && offered(&s, spell) && !offered(&s, other));
    s.pick(
        "linked land",
        |_, o| matches!(o,OptionDesc::ExileChoiceLand{card,..}if *card==island),
    );
    assert_eq!(s.st.stack.len(), 1);
    assert!(!offered(&s, spell));
    let land = s.find(C, Battlefield, "Island").unwrap();
    assert_eq!(s.st.object(land).controller, A);
    s.pass_all();
    assert!(!s.options().contains(&OptionDesc::PlayLand { card: extra }));
    assert_eq!(s.st.zones.exile.len(), 5);
    assert!(!offered(&s, spell));
}
#[test]
fn cr_607_4_losing_a_player_exiles_only_from_survivors_and_another_source_cannot_share() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Lantern Falls");
    sc.card(A, Hand, "Test Sweeper");
    sc.card(A, Hand, NAME);
    let mut s = begin(sc);
    let first = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Lantern Falls")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 4);
    let first_pool = s.st.zones.exile.clone();
    let land = s.find(A, Exile, "Forest").unwrap();
    assert!(offered(&s, land));
    s.cast(NAME).pay().pass_all().pass_all();
    assert!(offered(&s, land));
    s.cast("Test Sweeper").target_object(first).pay().pass_all();
    assert!(!offered(&s, land));
    assert_eq!(
        s.st.zones
            .exile
            .iter()
            .filter(|&&id| !first_pool.contains(&id) && offered(&s, id))
            .count(),
        2
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..} if *source==first)),
        2
    );
}
#[test]
fn refuse_unmatched_linkage_and_different_scope() {
    assert!(forge_test_blockers(POOL).is_empty());
    for bad in [
        POOL.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        POOL.replace("MayPlayIgnoreColor$ True", "MayPlayIgnoreColor$ False"),
        POOL.replace("MayPlayPlayer$ ActivePlayer", "MayPlayPlayer$ You"),
        POOL.replace("TriggeredCardController", "You"),
        POOL.replace("SpellAbility.MayPlaySource", "SpellAbility"),
        POOL.replace(
            "Secondary$ True | TriggerZones",
            "Static$ True | TriggerZones",
        ),
        POOL.replace("DigNum$ 2", "DigNum$ 0"),
        POOL.replace("DigNum$ 1", "DigNum$ 1 | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_refill_survives_the_source_but_does_not_supply_the_other_copy() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Sweeper");
    sc.card(A, Hand, NAME);
    let mut s = begin(sc);
    let first = s.find(A, Battlefield, NAME).unwrap();
    s.cast(NAME).pay().pass_all().pass_all();
    let red = s.find(A, Exile, "Test Red Splash").unwrap();
    s.pick(
        "cast from first cabinet",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..}if *card==red),
    )
    .pay();
    assert_eq!(s.st.stack.len(), 2);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ExileChoiceLand { .. })));
    s.cast("Test Sweeper").target_object(first).pay().pass_all();
    let before = s.st.zones.exile.len();
    s.pass_all().pass_all();
    let refill = &s.st.zones.exile[before..];
    assert_eq!(refill.len(), 2);
    assert!(refill.iter().all(|&id| !offered(&s, id)));
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::ExileChoiceLand { .. }))
            .count(),
        3
    );
}

//! D-2159. One exile event, then an immediate free spell.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const THIEF:&str="Name:Test Shore Collector
ManaCost:0
Types:Creature Elf
PT:1/1
K:Emerge:1 U:Artifact
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Start | TriggerDescription$ Text.
SVar:Start:DB$ Dig | DigNum$ 1 | ValidTgts$ Opponent | DestinationZone$ Exile | ChangeNum$ All | RememberChanged$ True | SubAbility$ Bin
SVar:Bin:DB$ ChangeZone | DefinedPlayer$ Targeted | Origin$ Graveyard | Destination$ Exile | IsCurse$ True | Mandatory$ True | AtRandom$ True | Hidden$ True | RememberChanged$ True | ChangeNum$ 1 | SubAbility$ Grip
SVar:Grip:DB$ ChangeZone | DefinedPlayer$ Targeted | Origin$ Hand | Destination$ Exile | IsCurse$ True | Mandatory$ True | AtRandom$ True | Hidden$ True | RememberChanged$ True | ChangeNum$ 1 | SubAbility$ Cast
SVar:Cast:DB$ Play | Amount$ 1 | ValidZone$ Exile | ValidSA$ Spell | Valid$ Card.IsRemembered | WithoutManaCost$ True | Optional$ True | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Emerge from artifact {1}{U}\\nWhen CARDNAME enters, take three cards from target opponent. You may cast one.";
const GULL: &str = "Name:Test Harbor Gull\nManaCost:5 U\nTypes:Creature Bird\nPT:3/1\nOracle:";
const FROG: &str = "Name:Test Lake Frog\nManaCost:6 G\nTypes:Creature Frog\nPT:3/3\nOracle:";
const SNAKE: &str = "Name:Test Reef Snake\nManaCost:8 B\nTypes:Creature Snake\nPT:6/2\nOracle:";
const VEIL: &str = "Name:Test Guard Reef\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[THIEF, GULL, FROG, SNAKE, VEIL], &[]),
        2159,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Plains", 5);
    sc.card(A, Hand, "Test Shore Collector");
    sc
}
fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Shore Collector").pass_all().target_player(B);
    s
}
#[test]
fn cr_608_2f_independent_random_cards_and_the_top_move_together_then_one_free_spell() {
    let mut sc = setup();
    sc.cards(B, Library, &["Swamp", "Island"]);
    sc.cards(B, Graveyard, &["Test Lake Frog", "Test Reef Snake"]);
    sc.cards(
        B,
        Hand,
        &["Test Reef Snake", "Test Harbor Gull", "Test Lake Frog"],
    );
    let mut s = start(sc);
    let mut rng = s.st.rng.clone();
    let picked = [
        s.st.zones.list(Library, B)[1],
        s.st.zones.list(Graveyard, B)[rng.below(2) as usize],
        s.st.zones.list(Hand, B)[rng.below(3) as usize],
    ];
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.rng, rng);
        assert_eq!(
            g.count(|e| matches!(e,Event::ZoneChange{old,to:Exile,..} if picked.contains(old))),
            3
        );
        assert_eq!(g.st.zones.exile.len(), 3);
        assert_eq!(g.who(), A);
        assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(g.options().len(), 2);
        let OptionDesc::Card { card } = g.options()[0] else {
            panic!()
        };
        let name = g.name(card);
        g.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(g.st.zones.exile.len(), 2);
        let entered = g.find(B, Battlefield, &name).unwrap();
        assert_eq!(chars(&g.st, entered).controller, A);
        assert_eq!(g.kind(), ChoiceKind::Priority);
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
}
#[test]
fn cr_609_3_missing_part_keeps_other_moves_declining_grants_no_later_play() {
    for zone in [Library, Graveyard, Hand] {
        let mut sc = setup();
        sc.card(B, zone, "Test Harbor Gull");
        let mut s = start(sc);
        s.pass_all();
        assert_eq!(s.options().len(), 1);
        s.respond(Response::Pick(vec![]));
        assert!(s.find(B, Exile, "Test Harbor Gull").is_some());
        assert!(!s.can_cast("Test Harbor Gull"));
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
    let mut sc = setup();
    sc.card(B, Library, "Mountain");
    let mut s = start(sc);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Exile, "Mountain").is_some());
}
#[test]
fn cr_608_2b_no_randomness_if_target_gains_hexproof() {
    let mut sc = setup();
    sc.card(B, Library, "Test Lake Frog");
    sc.cards(B, Hand, &["Test Guard Reef", "Swamp", "Forest"]);
    let mut s = start(sc);
    let rng = s.st.rng.clone();
    s.pass().cast("Test Guard Reef").pass_all().pass_all();
    assert_eq!(s.st.rng, rng);
    assert!(s.st.zones.exile.is_empty());
    assert!(s.st.stack.is_empty());
}
#[test]
fn require_the_same_player_randomness_destinations_and_cast_only() {
    for bad in [
        THIEF.replace("AtRandom$ True", "AtRandom$ False"),
        THIEF.replace("DefinedPlayer$ Targeted", "DefinedPlayer$ You"),
        THIEF.replace("Origin$ Hand", "Origin$ Library"),
        THIEF.replace("ValidSA$ Spell", "ValidSA$ Card"),
        THIEF.replace("Amount$ 1", "Amount$ 2"),
        THIEF.replace("Destination$ Exile", "Destination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

//! D-2568. Match costs printed inside a compiled token's own definition.
use card_model::{Keyword, ManaType::Red};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEY: &str = "test_guardian_golem";
const TOKEN:&str="Name:Golem Treasure Token
ManaCost:no cost
Types:Artifact Creature Golem Treasure
PT:1/1
A:AB$ Mana | Cost$ T Sac<1/CARDNAME/this token> | Produced$ Any | Amount$ 1 | SpellDescription$ Text.
Oracle:Text.";
const ARTIST:&str="Name:Test Carver
ManaCost:2
Types:Creature Human
PT:2/2
S:Mode$ Continuous | Affected$ Creature.Artifact+YouCtrl | AddKeyword$ Vigilance | Description$ Text.
T:Mode$ SpellCast | ValidCard$ Card.nonCreature | ValidActivatingPlayer$ You | Execute$ Make | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Make:DB$ Token | TokenScript$ test_guardian_golem | TokenOwner$ You
Oracle:Whenever you cast a noncreature spell, create a 1/1 colorless Golem Treasure artifact creature token with “{T}, Sacrifice this token: Add one mana of any color.”";
const TOOL: &str = "Name:Test Chisel\nManaCost:0\nTypes:Artifact\nOracle:Text.";
fn compiles(creator: &str, token: &str) -> bool {
    card_db::forge::Library::build(
        &[("name".into(), creator.into())],
        &[(KEY.into(), token.into())],
        None,
    )
    .cards
    .contains_key("Test Carver")
}

#[test]
fn a_token_cannot_supply_an_unprinted_tap_cost_or_another_abilitys_cost() {
    assert!(compiles(ARTIST, TOKEN));
    assert!(compiles(&ARTIST.replace(['“', '”'], "\""), TOKEN));
    for bad in [
        ARTIST.replace("1/1", "2/1"),
        ARTIST.replace("1/1 colorless", "1/1 blue"),
        ARTIST.replace("Golem Treasure", "Golem"),
        ARTIST.replace("Add one", "Add two"),
        ARTIST.replace("Sacrifice this token", "Sacrifice another creature"),
        ARTIST.replace("any color.”", "any color.\""),
        ARTIST.replace("any color.”", "any color.”\\n{T}: Add {R}."),
        ARTIST.replace("create a", "create two"),
    ] {
        assert!(!compiles(&bad, TOKEN), "{bad}");
    }
    assert!(!compiles(
        ARTIST,
        &TOKEN.replace("Cost$ T Sac", "Cost$ Sac")
    ));
    assert!(!compiles(ARTIST, &TOKEN.replace("Amount$ 1", "Amount$ 2")));
}

#[test]
fn the_created_creature_obeys_the_tap_restriction_before_being_sacrificed() {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[ARTIST, TOOL], &[(KEY, TOKEN)]),
        2568,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Carver");
    sc.card(A, Hand, "Test Chisel");
    let mut g = Script::new(sc.build());
    g.cast("Test Chisel").pass_all();
    let token =
        g.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| g.st.object(id).is_token)
            .unwrap();
    let c = chars(&g.st, token);
    assert!(c.has(Keyword::Vigilance));
    assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
    assert!(!g.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==token)));
    g.pass_all();
    let turn = g.st.turn.turn_number;
    for _ in 0..60 {
        if g.st.turn.turn_number > turn && g.st.turn.active == A && g.kind() == ChoiceKind::Priority
        {
            break;
        }
        match g.kind() {
            ChoiceKind::Priority => g.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                g.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    assert!(g.st.turn.turn_number > turn && g.st.turn.active == A);
    g.st = load_json(&save_json(&g.st)).unwrap();
    g.pick(
        "tap and sacrifice the creature",
        |_, o| matches!(o,OptionDesc::TapForMana{source,mana:Red,..} if *source==token),
    );
    assert_eq!(g.st.player(A).mana_pool.amounts[Red.index()], 1);
    assert!(!g.st.objects.contains_key(&token));
    g.st.check_invariants().unwrap();
}

//! D-1815. Test each seat against its own discards in one batch.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const LOSS:&str="Name:Test Dust Giant
ManaCost:0
Types:Creature Giant
PT:3/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ CastOff | TriggerDescription$ Text.
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ CastOff | Secondary$ True | TriggerDescription$ Text.
SVar:CastOff:DB$ Discard | Mode$ TgtChoose | Defined$ Player.Opponent | NumCards$ 1 | RememberDiscarded$ True | SubAbility$ Visit
SVar:Visit:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Penalty | SubAbility$ End
SVar:Penalty:DB$ LoseLife | LifeAmount$ 4 | ConditionCheckSVar$ N | ConditionSVarCompare$ EQ0 | Defined$ Player.IsRemembered
SVar:End:DB$ Cleanup | ClearRemembered$ True
SVar:N:Remembered$Valid Card.nonLand+RememberedPlayerOwn
Oracle:Text.";
const BOX: &str = "Name:Test Rain Barrel\nManaCost:1\nTypes:Artifact\n\
R:Event$ Moved | ValidCard$ Card.YouCtrl | EffectOnly$ True | ActiveZones$ Battlefield | Discard$ True | ReplaceWith$ Store | Optional$ True | Description$ Text.\n\
SVar:Store:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | NoShuffle$ True | Hidden$ True\nOracle:Text.";

fn scene(loss: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[loss, BOX], &[]),
        1815,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, "Test Dust Giant");
    sc
}

#[test]
fn cr_101_4_lands_and_empty_hands_lose_life_only_after_every_choice() {
    let mut sc = scene(LOSS);
    sc.cards(B, Hand, &["Forest", "Test Rain Barrel"]);
    sc.cards(C, Hand, &["Test Rain Barrel", "Forest"]);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, "Test Dust Giant").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("each opponent who didn't discard a nonland card this way loses 4 life"),
        "{text}"
    );
    s.cast("Test Dust Giant").pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, B));
    s.respond(Response::Pick(vec![0]));
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, C));
    assert!(player_view(&s.st, D).decision.is_none());
    assert_eq!(s.st.zones.hands[B.index()].len(), 2);
    assert!(s.st.players.iter().all(|p| p.life == 40));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick(vec![0]));
        assert!(g.find(B, Graveyard, "Forest").is_some());
        assert!(g.find(C, Graveyard, "Test Rain Barrel").is_some());
        for (p, life) in [(A, 40), (B, 36), (C, 40), (D, 36)] {
            assert_eq!(g.st.player(p).life, life, "{p:?}");
        }
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_701_9c_discard_to_hidden_library_provides_no_characteristics() {
    let mut sc = scene(LOSS);
    sc.card(B, Battlefield, "Test Rain Barrel");
    let card = sc.card(B, Hand, "Test Dust Giant");
    sc.card(C, Hand, "Test Rain Barrel");
    let mut s = Script::new(sc.build());
    s.cast("Test Dust Giant").pass_all().pass_all();
    while s.kind() == ChoiceKind::Discard {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!((s.kind(), s.who()), (ChoiceKind::DiscardOnTop, B));
    s.pick("park", |_, o| *o == OptionDesc::Card { card });
    assert!(s.find(B, Library, "Test Dust Giant").is_some());
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(s.st.player(C).life, 40);
}

#[test]
fn cr_608_2h_type_match_uses_only_cards_discarded_this_way() {
    let mut sc = scene(&LOSS.replace("Card.nonLand+", "Creature."));
    sc.card(B, Graveyard, "Test Dust Giant");
    sc.card(B, Hand, "Test Rain Barrel");
    sc.card(C, Hand, "Test Dust Giant");
    let mut s = Script::new(sc.build());
    s.cast("Test Dust Giant").pass_all().pass_all();
    while s.kind() == ChoiceKind::Discard {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(s.st.player(C).life, 40);
}

#[test]
fn reject_mismatched_recipients_conditions_and_memory() {
    for (a, b) in [
        ("RememberDiscarded$ True | ", ""),
        ("RepeatPlayers$ Player.Opponent", "RepeatPlayers$ Player"),
        ("Player.IsRemembered", "You"),
        ("EQ0", "GT1"),
        ("nonLand+", "nonLand+YouOwn+"),
        ("LifeAmount$ 4", "LifeAmount$ 4 | SubAbility$ End"),
    ] {
        assert!(
            !forge_test_blockers(&LOSS.replace(a, b)).is_empty(),
            "{a} -> {b}"
        );
    }
}

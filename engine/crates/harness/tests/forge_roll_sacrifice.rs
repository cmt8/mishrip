//! D-2023. A roll selects one instruction, then players make its choices.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Cloud Verdict";
const VERDICT:&str="Name:Test Cloud Verdict
ManaCost:0
Types:Sorcery
A:SP$ RollDice | Sides$ 1 | ResultSubAbilities$ 1:Pick,2:Group,3:Largest | SpellDescription$ Text.
SVar:Pick:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | SubAbility$ Ask | StackDescription$ SpellDescription | SpellDescription$ Text.
SVar:Ask:DB$ Sacrifice | Defined$ ChosenPlayer | SacValid$ Creature | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearChosenPlayer$ True
SVar:Group:DB$ Sacrifice | Defined$ Player.Opponent | SacValid$ Creature | SpellDescription$ Text.
SVar:Largest:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Find | SubAbility$ Cull | SpellDescription$ Text.
SVar:Find:DB$ ChooseCard | Defined$ Player.IsRemembered | Choices$ Creature.greatestPowerControlledByRemembered | Mandatory$ True | Reveal$ True | RememberChosen$ True
SVar:Cull:DB$ SacrificeAll | ValidCards$ Card.IsRemembered | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const SMALL: &str = "Name:Test Cloud Jay\nManaCost:0\nTypes:Creature Bird\nPT:1/4\nOracle:";
const LARGE: &str = "Name:Test Cloud Hawk\nManaCost:1\nTypes:Creature Bird\nPT:3/2\nOracle:";
const SAFE: &str = "Name:Test Cloud Shelter\nManaCost:3\nTypes:Enchantment\nS:Mode$ CantSacrifice | ValidCard$ Card.YouCtrl | ValidCause$ SpellAbility.OppCtrl | ForCost$ False | Description$ Text.\nOracle:Text.";

fn game(modifier: u32) -> Scenario {
    let card = VERDICT.replace("Sides$ 1", &format!("Sides$ 1 | Modifier$ {modifier}"));
    let blocked = forge_test_blockers(&card);
    assert!(blocked.is_empty(), "{blocked:?}");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&card, SMALL, LARGE, SAFE], &[]),
        2023,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn choose_an_opponent_only_at_resolution_then_that_player_decides() {
    let mut sc = game(0);
    let small = sc.card(B, Battlefield, "Test Cloud Jay");
    let large = sc.card(B, Battlefield, "Test Cloud Hawk");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("choose an opponent") && text.contains("greatest power"),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, A));
    assert_eq!(s.options().len(), 2);
    let mut empty = Script::new(load_json(&save_json(&s.st)).unwrap());
    empty.pick("empty board", |_, o| *o == OptionDesc::Player { player: C });
    assert_eq!(empty.kind(), ChoiceKind::Priority);
    assert!(empty.st.still_there(small) && empty.st.still_there(large));
    s.pick("player", |_, o| *o == OptionDesc::Player { player: B });
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("jay", |_, o| *o == OptionDesc::Card { card: small });
        assert!(g.st.still_there(large));
        assert!(g.find(B, Graveyard, "Test Cloud Jay").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn multiple_sacrifices_wait_for_every_player_and_compare_each_board_separately() {
    for strongest in [false, true] {
        let mut sc = game(if strongest { 2 } else { 1 });
        let small = sc.card(B, Battlefield, "Test Cloud Jay");
        let large = sc.card(B, Battlefield, "Test Cloud Hawk");
        let only = sc.card(C, Battlefield, "Test Cloud Jay");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
        assert_eq!(s.options().len(), if strongest { 1 } else { 2 });
        let chosen = if strongest { large } else { small };
        s.pick("first", |_, o| *o == OptionDesc::Card { card: chosen });
        assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, C));
        assert!(s.st.still_there(chosen));
        s.pick("second", |_, o| *o == OptionDesc::Card { card: only });
        assert!(!s.st.still_there(chosen) && !s.st.still_there(only));
        assert!(s.st.still_there(if strongest { small } else { large }));
    }
}
#[test]
fn opposing_sacrifice_prohibition_applies_to_all_rows() {
    for modifier in 0..3 {
        let mut sc = game(modifier);
        sc.card(B, Battlefield, "Test Cloud Shelter");
        let large = sc.card(B, Battlefield, "Test Cloud Hawk");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        if modifier == 0 {
            s.pick("shielded player", |_, o| {
                *o == OptionDesc::Player { player: B }
            });
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.still_there(large));
    }
}
#[test]
fn reject_changed_player_criteria_and_incomplete_chains() {
    for bad in [
        VERDICT.replace("Defined$ ChosenPlayer", "Defined$ You"),
        VERDICT.replace("ClearChosenPlayer$ True", "ClearChosenPlayer$ False"),
        VERDICT.replace("SacValid$ Creature", "SacValid$ Creature | Amount$ 3"),
        VERDICT.replace("Mandatory$ True", "Mandatory$ False"),
        VERDICT.replace("1:Pick", "1-2:Pick"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

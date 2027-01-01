//! D-1294. Resolve each choice and action before making the next.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const HOST:&str="Name:Test Green Table
ManaCost:2
Types:Artifact
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ First | TriggerDescription$ Text.
SVar:First:DB$ ChoosePlayer | Defined$ You | Choices$ Player | RememberChosen$ True | ChoiceTitle$ First | SubAbility$ Place
SVar:Place:DB$ PutCounter | Defined$ ChosenPlayer | Choices$ Creature.ControlledBy ChosenPlayer | ChoiceTitle$ Choose one | Chooser$ ChosenPlayer | Placer$ ChosenPlayer | CounterType$ P1P1 | CounterNum$ 2 | SubAbility$ Second
SVar:Second:DB$ ChoosePlayer | Defined$ You | Choices$ Player.!IsRemembered | RememberChosen$ True | ChoiceTitle$ Second | SubAbility$ Deal
SVar:Deal:DB$ Draw | Defined$ ChosenPlayer | SubAbility$ Third
SVar:Third:DB$ ChoosePlayer | ConditionCheckSVar$ Enough | ConditionSVarCompare$ GE3 | Defined$ You | Choices$ Player.!IsRemembered | RememberChosen$ True | ChoiceTitle$ Third | SubAbility$ Make
SVar:Make:DB$ Token | ConditionCheckSVar$ Enough | ConditionSVarCompare$ GE3 | TokenAmount$ 2 | TokenScript$ c_a_test_gem | TokenOwner$ ChosenPlayer | SubAbility$ Clear
SVar:Enough:PlayerCountPlayers$Amount
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const TOKEN: (&str, &str) = (
    "c_a_test_gem",
    "Name:Test Gem\nManaCost:no cost\nTypes:Artifact\nOracle:",
);
const FOX: &str =
    "Name:Test Snow Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nK:Shroud\nOracle:Shroud";
const EXTRA:&str="Name:Test Extra Ring
ManaCost:1
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Creature.YouCtrl+inZoneBattlefield,Planeswalker.YouCtrl+inZoneBattlefield,You | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X
SVar:X:ReplaceCount$CounterNum/Plus.1
Oracle:Text.";
fn scene(players: u8) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[HOST, FOX, EXTRA], &[TOKEN]),
        1294,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 8);
    }
    let host = sc.card(A, Battlefield, "Test Green Table");
    sc.card(B, Battlefield, "Test Extra Ring");
    let foxes = sc.cards(B, Battlefield, &["Test Snow Fox", "Test Snow Fox"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("a second player") && text.contains("a third player"),
        "{text}"
    );
    s.pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCounterPlacer, A));
    (s, foxes)
}
fn pick(s: &mut Script, p: PlayerId) {
    s.pick("recipient", |_, o| *o == OptionDesc::Player { player: p });
}
fn options(s: &Script) -> Vec<PlayerId> {
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::Player { player } => *player,
            _ => panic!(),
        })
        .collect()
}
#[test]
fn resolve_counters_draw_and_tokens_in_order_with_distinct_recipients() {
    let (mut s, foxes) = scene(4);
    assert_eq!(options(&s), [A, B, C, D]);
    pick(&mut s, B);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, B));
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("shrouded fox", |_, o| {
            *o == OptionDesc::Card { card: foxes[1] }
        });
        assert_eq!(g.st.object(foxes[0]).counters_of(CounterKind::PlusOne), 0);
        // The counter replacement is controlled by the chooser and
        // responds only when that player places the counters.
        assert_eq!(g.st.object(foxes[1]).counters_of(CounterKind::PlusOne), 3);
        assert_eq!((g.kind(), g.who()), (ChoiceKind::ChooseCardDrawer, A));
        assert_eq!(options(g), [A, C, D]);
        pick(g, A);
        assert!(g.find(A, Hand, "Forest").is_some());
        assert_eq!((g.kind(), g.who()), (ChoiceKind::ChooseTokenCreator, A));
        assert_eq!(options(g), [C, D]);
        pick(g, D);
        assert_eq!(
            g.count(|e| matches!(e, Event::TokenCreated { controller: D, .. })),
            2
        );
        assert_eq!(g.kind(), ChoiceKind::Priority);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn no_creature_is_required_and_the_only_remaining_player_gets_tokens() {
    let (mut s, _) = scene(3);
    pick(&mut s, A);
    assert_eq!(s.kind(), ChoiceKind::ChooseCardDrawer);
    assert_eq!(options(&s), [B, C]);
    pick(&mut s, C);
    assert!(s.find(C, Hand, "Forest").is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::TokenCreated { controller: B, .. })),
        2
    );
    assert_eq!(s.count(|e| matches!(e, Event::CountersPut { .. })), 0);
}
#[test]
fn a_duel_has_only_two_recipients() {
    let (mut s, _) = scene(2);
    pick(&mut s, A);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Hand, "Forest").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 0);
}
#[test]
fn ambiguous_choices_and_recipients_stay_blocked() {
    for bad in [
        HOST.replace("Chooser$ ChosenPlayer", "Chooser$ You"),
        HOST.replace("Placer$ ChosenPlayer", "Placer$ You"),
        HOST.replace("Player.!IsRemembered", "Player"),
        HOST.replace("ConditionSVarCompare$ GE3", "ConditionSVarCompare$ GE4"),
        HOST.replace("PlayerCountPlayers$Amount", "Count$LifeTotal"),
        HOST.replace("TokenOwner$ ChosenPlayer", "TokenOwner$ You"),
        HOST.replace("CounterNum$ 2", "CounterNum$ 3"),
        HOST.replace("RememberChosen$ True", "RememberChosen$ False"),
        HOST.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

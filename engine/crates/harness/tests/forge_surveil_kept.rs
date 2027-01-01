//! D-2477. CR 701.25, 603.4, 608.2c, 121.2, 614.6.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Understudy";
const CARD:&str="Name:Test Understudy
ManaCost:0
Types:Creature Spirit
PT:2/1
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Watch | TriggerDescription$ Text.
SVar:Watch:DB$ Surveil | Amount$ 2 | RememberKept$ True | SubAbility$ Read
SVar:Read:DB$ Draw | NumCards$ N | SubAbility$ Hurt
SVar:Hurt:DB$ LoseLife | LifeAmount$ L | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:N:Remembered$Amount
SVar:L:SVar$N/Times.3
T:Mode$ Drawn | ValidCard$ Card.YouCtrl | CheckSVar$ G | SVarCompare$ GE8 | TriggerZones$ Battlefield | Execute$ Drain | TriggerDescription$ Text.
SVar:Drain:DB$ LoseLife | ValidTgts$ Opponent | LifeAmount$ 1 | SubAbility$ Mend
SVar:Mend:DB$ GainLife | Defined$ You | LifeAmount$ 1
SVar:G:Count$ValidGraveyard Permanent.YouOwn
Oracle:Text.";
const REMOVE: &str = "Name:Test Graveyard Brush\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BONUS: &str = "Name:Test Clearer Sight\nManaCost:1\nTypes:Enchantment\nS:Mode$ SurveilNum | Num$ 2 | ValidPlayer$ You | Optional$ True | Description$ Text.\nOracle:You may look at an additional two cards each time you surveil.";
const EXTRA: &str = "Name:Test Reader of Echoes\nManaCost:1\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\nSVar:Read:DB$ Draw | NumCards$ 2 | Defined$ You\nOracle:Text.";
const ASH: &str = "Name:Test Powder\nManaCost:0\nTypes:Artifact\nR:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Send | Description$ Text.\nSVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn setup(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CARD, REMOVE, BONUS, EXTRA, ASH], &[]),
        2477,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.library(A, "Forest", n);
    sc.library(B, "Plains", 6);
    sc
}
fn enter(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("surveil 2") && text.contains("put on top this way"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all().pass_all();
    s
}
#[test]
fn empty_short_and_full_libraries_count_only_the_cards_left_on_top() {
    for (n, away) in [(0, 0), (1, 0), (1, 1), (2, 0), (5, 1), (5, 2)] {
        let mut s = enter(setup(n));
        let kept = n.min(2) - away;
        if n > 0 {
            assert_eq!(s.kind(), ChoiceKind::SurveilGraveyard);
            s.respond(Response::Pick((0..away).collect()));
            if kept > 1 {
                s.respond(Response::Order(vec![1, 0]));
            }
            s.keep_graveyard_order();
        }
        assert_eq!(s.st.zones.list(Hand, A).len(), kept);
        assert_eq!(s.st.zones.list(Graveyard, A).len(), away);
        assert_eq!(s.st.player(A).life, 40 - 3 * kept as i32);
        assert!(!s.st.is_over());
    }
}
#[test]
fn extras_change_the_retained_group_and_resume_after_reload() {
    let mut sc = setup(4);
    sc.card(A, Battlefield, "Test Clearer Sight");
    let mut s = enter(sc);
    s.pick("see two more", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.options().len(), 4);
    assert!(player_view(&s.st, B).decision.is_none());
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.kind(), ChoiceKind::ScryOrder);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.respond(Response::Order(vec![1, 2, 0]));
        assert_eq!(g.st.zones.list(Hand, A).len(), 3);
        assert_eq!(g.st.player(A).life, 31);
    }
    assert_eq!(save_json(&s.st), save_json(&copy.st));
}
#[test]
fn additional_draws_do_not_increase_the_life_loss() {
    let mut sc = setup(5);
    sc.card(A, Battlefield, "Test Reader of Echoes");
    let mut s = enter(sc);
    s.respond(Response::Pick(vec![]))
        .respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.player(A).drawn_this_turn, 4);
    assert_eq!(s.st.player(A).life, 34);
}
#[test]
fn a_redirected_graveyard_card_still_did_not_go_on_top() {
    let mut sc = setup(0);
    sc.cards(A, Library, &["Test Powder", "Forest"]);
    let mut s = enter(sc);
    let i = s
        .options()
        .iter()
        .position(
            |o| matches!(o,OptionDesc::Card{card} if Some(*card)==s.find(A,Library,"Test Powder")),
        )
        .unwrap();
    s.respond(Response::Pick(vec![i]));
    assert!(s.find(A, Exile, "Test Powder").is_some());
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert_eq!(s.st.player(A).life, 37);
}
#[test]
fn the_new_graveyard_card_counts_at_the_draw_then_the_trigger_rechecks() {
    for remove in [false, true] {
        let mut sc = setup(2);
        sc.cards(A, Graveyard, &["Plains"; 7]);
        sc.card(A, Hand, "Test Graveyard Brush");
        let mut s = enter(sc);
        s.respond(Response::Pick(vec![0])).target_player(B);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.player(A).life, 37);
        if remove {
            let id = s.find(A, Graveyard, "Forest").unwrap();
            s.cast("Test Graveyard Brush")
                .target_object(id)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if remove { 37 } else { 38 });
        assert_eq!(s.st.player(B).life, if remove { 40 } else { 39 });
    }
}
#[test]
fn malformed_links_or_other_effects_stay_blocked() {
    for (from, to) in [
        ("RememberKept$ True", "RememberKept$ False"),
        ("Times.3", "Times.0"),
        ("$N/Times", "$G/Times"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("NumCards$ N", "NumCards$ N | Defined$ Opponent"),
    ] {
        let malformed = CARD.replace(from, to);
        assert!(!forge_test_blockers(&malformed).is_empty(), "{from}");
    }
}

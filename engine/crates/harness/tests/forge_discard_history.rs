//! D-1678. See docs/rules-notes/d1678-discard-history.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Evening Lamp\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | CheckSVar$ Seen | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Seen:PlayerCountPlayers$CardsDiscardedThisTurn\nSVar:Heal:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const STORM: &str = "Name:Test Windstorm\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Mode$ Random | Defined$ Player | NumCards$ 3 | SpellDescription$ Text.\nOracle:Each player discards three cards at random.";
const DUST: &str = "Name:Test Dust\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Mode$ Random | Defined$ Opponent | NumCards$ 3 | SpellDescription$ Text.\nOracle:Each opponent discards three cards at random.";
const FOX: &str =
    "Name:Test Quick Fox\nManaCost:3\nTypes:Creature Fox\nPT:2/2\nK:Cycling:0\nOracle:Text.";
const SHELF: &str = "Name:Test High Shelf\nManaCost:3\nTypes:Artifact\n\
 R:Event$ Moved | ValidCard$ Card.YouCtrl | Discard$ True | EffectOnly$ True | ActiveZones$ Battlefield | Optional$ True | ReplaceWith$ Keep | Description$ Text.\n\
 SVar:Keep:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | Hidden$ True | NoShuffle$ True\nOracle:Text.";
const RENEW: &str = "Name:Test Renewal\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Mode$ Hand | Defined$ You | SubAbility$ Refill | SpellDescription$ Text.\nSVar:Refill:DB$ Draw | NumCards$ Total\nSVar:Total:PlayerCountPropertyYou$CardsDiscardedThisTurn\nOracle:Text.";
const TAX: &str = "Name:Test Paper Tax\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | Cost$ 0 Discard<1/Card> | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:PlayerCountPropertyYou$CardsDiscardedThisTurn\nOracle:Text.";
const DRAW: &str = "Name:Test Pages\nManaCost:0\nTypes:Instant\nA:SP$ Draw | ValidTgts$ Opponent | Defined$ You | NumCards$ N | SpellDescription$ Text.\nSVar:N:TargetedPlayer$CardsDiscardedThisTurn\nOracle:Text.";
const READ: &str = "Name:Test Read\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ N | SpellDescription$ Text.\nSVar:N:PlayerCountPlayers$ConditionGE1 CardsDiscardedThisTurn\nOracle:Text.";
const COUNT: &str = "Name:Test Count\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ N | SpellDescription$ Text.\nSVar:N:PlayerCountOpponents$CardsDiscardedThisTurn\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                WATCH, STORM, DUST, RENEW, FOX, SHELF, TAX, DRAW, READ, COUNT,
            ],
            &[],
        ),
        1678,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}

#[test]
fn cr_603_4_one_trigger_for_any_number_of_actual_discards() {
    for n in [0, 1, 4] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Windstorm");
        sc.card(A, Battlefield, "Test Evening Lamp");
        for _ in 0..n {
            sc.card(B, Hand, "Test Quick Fox");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Windstorm")
            .pay()
            .pass_all()
            .keep_graveyard_order();
        assert_eq!(s.st.player(B).discarded_this_turn, n.min(3));
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(s.st.stack.len(), usize::from(n > 0));
    }
}

#[test]
fn cr_701_9c_a_hidden_discard_has_a_public_total_that_resets_next_turn() {
    let mut sc = scene();
    let lamp = sc.card(A, Battlefield, "Test Evening Lamp");
    sc.card(A, Battlefield, "Test High Shelf");
    sc.card(A, Hand, "Test Windstorm");
    let old = sc.card(A, Hand, "Test Quick Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(lamp)).join(" ");
    assert!(
        text.contains("if a player discarded a card this turn"),
        "{text}"
    );
    s.cast("Test Windstorm").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
    s.pick(
        "put on top",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==old),
    );
    assert!(s.find(A, Graveyard, "Test Quick Fox").is_none());
    assert_eq!(player_view(&s.st, B).players[0].discarded_this_turn, 1);
    assert_eq!(
        player_view(&s.st, B).players[0].nonlands_discarded_this_turn,
        0
    );
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
    for _ in 0..10 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.player(A).discarded_this_turn, 0);
}
#[test]
fn cr_702_29c_cycling_and_costs_each_count_one_even_if_casting_does_not() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &["Test Quick Fox", "Test Paper Tax", "Test Evening Lamp"],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Quick Fox").pay().pass_all();
    assert_eq!(s.st.player(A).discarded_this_turn, 1);
    let forest = s.find(A, Hand, "Forest").unwrap();
    s.cast("Test Paper Tax")
        .pick(
            "discard",
            |_, o| matches!(o,OptionDesc::Card{card} if *card==forest),
        )
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    s.cast("Test Evening Lamp").pay().pass_all();
    assert_eq!(s.st.player(A).discarded_this_turn, 2);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 44);
}

#[test]
fn cr_608_2h_distinguish_total_cards_players_and_one_target() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &["Test Dust", "Test Read", "Test Count", "Test Pages"],
    );
    sc.cards(B, Hand, &["Forest", "Forest", "Forest"]);
    sc.card(C, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Dust").pay().pass_all().keep_graveyard_order();
    assert_eq!(s.st.player(A).discarded_this_turn, 0);
    s.cast("Test Read").pay().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    s.cast("Test Count").pay().pass_all();
    assert_eq!(s.st.player(A).life, 46);
    s.cast("Test Pages").target_player(B).pay().pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 3);
}
#[test]
fn cr_608_2h_a_later_instruction_reads_the_discards_just_made() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Renewal", "Test Quick Fox", "Forest"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Quick Fox").pay().pass_all();
    s.cast("Test Renewal")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.st.player(A).discarded_this_turn, 3);
    assert_eq!(s.st.zones.hands[A.index()].len(), 3);
}

#[test]
fn reject_misbound_discard_amounts() {
    for bad in [
        DRAW.replace("ValidTgts$ Opponent", "ValidTgts$ Creature"),
        DRAW.replace("Defined$ You", "Defined$ Opponent"),
        WATCH.replace("ThisTurn", "LastTurn"),
        READ.replace("GE1", "GE3"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

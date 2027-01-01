//! D-2579. See docs/rules-notes/d2579-loss-villainous.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Judge of Ash";
const WATCH: &str = "Name:Test Judge of Ash\nManaCost:3\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Make | TriggerDescription$ Text.\n\
 SVar:Make:DB$ Token | TokenScript$ test_seed | TokenOwner$ You | ConditionCheckSVar$ Loss | ConditionSVarCompare$ GE2 | SubAbility$ Offer\n\
 SVar:Offer:DB$ VillainousChoice | Defined$ Opponent.LostLifeThisTurn GE2 | Choices$ Gift,Toss\n\
 SVar:Gift:DB$ Draw | Defined$ You | NumCards$ 1\n\
 SVar:Toss:DB$ Discard | Defined$ Remembered | NumCards$ 1 | Mode$ TgtChoose\n\
 SVar:Loss:PlayerCountRegisteredOpponents$HighestLifeLostThisTurn\n\
 Oracle:At the beginning of your end step, create a Seed token if an opponent lost 2 or more life this turn. Then each opponent who lost 2 or more life this turn faces a villainous choice — You draw a card, or that player discards a card.";
const TOKEN: (&str, &str) = (
    "test_seed",
    "Name:Seed\nManaCost:no cost\nTypes:Artifact\nOracle:",
);
const FALL: &str = "Name:Test Ember\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RISE: &str = "Name:Test Relief\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";

fn scene(p: PlayerId) -> Scenario {
    let mut s = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[WATCH, FALL, RISE], &[TOKEN]),
        2579,
    );
    for player in [A, B, C, D] {
        s.library(player, "Forest", 8);
    }
    s.turn(p, Step::PostcombatMain);
    s.card(p, Battlefield, NAME);
    s.cards(p, Hand, &["Test Ember"; 6]);
    s.card(p, Hand, "Test Relief");
    s
}
fn lose(g: &mut Script, p: PlayerId) {
    g.cast("Test Ember").target_player(p).pay().pass_all();
}
fn offer(g: &Script, who: PlayerId) {
    assert!(
        matches!(g.kind(), ChoiceKind::ChooseOne { .. }),
        "{:?}",
        g.kind()
    );
    assert_eq!(g.who(), who);
    assert_eq!(g.options().len(), 2);
    assert!(
        matches!(&g.options()[0], OptionDesc::Instruction{index:0,text} if text.contains("draws a card"))
    );
    assert!(
        matches!(&g.options()[1], OptionDesc::Instruction{index:1,text} if text.contains("Discard"))
    );
}
fn choose(g: &mut Script, index: u8) {
    g.pick(
        "choice",
        |_, o| matches!(o,OptionDesc::Instruction{index:i,..} if *i==index),
    );
}

#[test]
fn always_triggers_but_does_not_combine_losses_or_include_its_controller() {
    let mut g = Script::new(scene(A).build());
    let id = g.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(g.st.card_def(id)).join(" ");
    assert!(
        text.contains("end step, create")
            && text.contains("token if an opponent lost 2")
            && text.contains("each opponent who lost 2"),
        "{text}"
    );
    for p in [A, A, B, C] {
        lose(&mut g, p);
    }
    g.pass_all();
    assert_eq!(g.st.stack.len(), 1);
    g.pass_all();
    assert_eq!(g.kind(), ChoiceKind::Priority);
    assert_eq!(
        g.count(|e| matches!(
            e,
            Event::TokenCreated { .. } | Event::InstructionChosen { .. }
        )),
        0
    );
}

#[test]
fn losses_in_response_count_and_subsequent_gain_does_not_reduce_them() {
    let mut g = Script::new(scene(A).build());
    lose(&mut g, B);
    g.pass_all();
    assert_eq!(g.st.stack.len(), 1);
    lose(&mut g, B);
    g.cast("Test Relief").target_player(B).pay().pass_all();
    assert!(g.st.player(B).life > 40);
    g.pass_all();
    assert_eq!(
        g.count(|e| matches!(e, Event::TokenCreated { controller: A, .. })),
        1
    );
    offer(&g, B);
    assert!(g.st.zones.hands[B.index()].is_empty());
    choose(&mut g, 1);
    assert_eq!(g.kind(), ChoiceKind::Priority);
    assert_eq!(
        g.count(|e| matches!(e, Event::Drew { .. } | Event::Discarded { .. })),
        0
    );
}

#[test]
fn finish_one_opponents_choice_before_the_next_and_resume_a_private_discard() {
    let mut s = scene(C);
    s.cards(A, Hand, &["Island", "Plains"]);
    let mut g = Script::new(s.build());
    for p in [B, A, D, D, B, A] {
        lose(&mut g, p);
    }
    g.pass_all().pass_all();
    assert_eq!(
        g.count(|e| matches!(e, Event::TokenCreated { controller: C, .. })),
        1
    );
    offer(&g, D);
    choose(&mut g, 0);
    assert_eq!(g.count(|e| matches!(e, Event::Drew { player: C, .. })), 1);
    offer(&g, A);
    choose(&mut g, 1);
    assert_eq!(g.kind(), ChoiceKind::Discard);
    assert_eq!(g.who(), A);
    for stranger in [B, C, D] {
        assert!(player_view(&g.st, stranger).decision.is_none());
    }
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&mut g, &mut saved] {
        game.respond(Response::Pick(vec![1]));
        assert_eq!(game.st.zones.graveyards[A.index()].len(), 1);
        offer(game, B);
        choose(game, 0);
        assert_eq!(game.kind(), ChoiceKind::Priority);
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
    assert_eq!(g.count(|e| matches!(e, Event::Drew { player: C, .. })), 2);
    let players = g
        .events
        .iter()
        .filter_map(|e| {
            if let Event::InstructionChosen { player, .. } = e {
                Some(*player)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(players, [D, A, B]);
}

#[test]
fn departed_opponents_loss_still_creates_the_token_but_never_a_choice() {
    let mut s = scene(A);
    s.life(B, 2);
    let mut g = Script::new(s.build());
    lose(&mut g, B);
    lose(&mut g, B);
    assert!(!g.st.in_game(B));
    g.pass_all().pass_all();
    assert_eq!(
        g.count(|e| matches!(e, Event::TokenCreated { controller: A, .. })),
        1
    );
    assert_eq!(g.kind(), ChoiceKind::Priority);
    assert_eq!(g.count(|e| matches!(e, Event::InstructionChosen { .. })), 0);
}

#[test]
fn recipient_threshold_and_both_branches_are_checked_together() {
    for bad in [
        WATCH.replace("RegisteredOpponents", "DefinedRegistered"),
        WATCH.replace("GE2", "GE0"),
        WATCH.replace("LostLifeThisTurn GE2", "LostLifeThisTurn GE1"),
        WATCH.replace("Opponent.LostLifeThisTurn", "Player.LostLifeThisTurn"),
        WATCH.replace("ConditionSVarCompare$ GE2", "ConditionSVarCompare$ EQ2"),
        WATCH.replace("each opponent who lost 2", "each opponent who lost 1"),
        WATCH.replace("Gift,Toss", "Toss,Gift"),
        WATCH.replace("Defined$ Remembered", "Defined$ You"),
        WATCH.replace("Draw | Defined$ You", "Draw | Defined$ Remembered"),
        WATCH.replace("Mode$ TgtChoose", "Mode$ Random"),
        WATCH.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        WATCH.replace("NumCards$ 1", "NumCards$ 2"),
        WATCH.replace("SubAbility$ Offer", "TokenAmount$ 2 | SubAbility$ Offer"),
    ] {
        let why = forge_test_blockers_with_tokens(&bad, &[TOKEN]);
        assert!(!why.is_empty(), "accepted {bad}");
    }
}

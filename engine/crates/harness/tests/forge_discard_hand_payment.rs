//! D-1122, D-1165. Whole-hand payments and draws for the cards discarded.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BELL: &str = "Name:Test Mist Bell\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ RingTemptsYou | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Pay | TriggerDescription$ Text.\n\
 SVar:Pay:AB$ Draw | Cost$ Discard<1/Hand> | NumCards$ 2\nOracle:Text.";
const COUNT: &str = "Name:Test Ending Mist\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Trade | TriggerDescription$ Text.\n\
 SVar:Trade:AB$ Draw | Cost$ Discard<1/Hand> | NumCards$ X\nSVar:X:Count$ThisTurnCast_Card.YouCtrl\nOracle:Text.";
const TRADE: &str = "Name:Test Fresh Mist\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | Execute$ Refresh | OptionalDecider$ You | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Refresh:AB$ Draw | Cost$ Discard<1/Hand> | NumCards$ N\nSVar:N:Discarded$Amount\nOracle:Text.";
const INVITE: &str = "Name:Test Mist Invite\nManaCost:0\nTypes:Instant\nA:SP$ RingTemptsYou | SpellDescription$ Text.\nOracle:Text.";
const MAD: &str = "Name:Test Mist Rush\nManaCost:5 R\nTypes:Sorcery\nK:Madness:2 R\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const WIND: &str = "Name:Test Mist Wind\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Mist Toll\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | UnlessCost$ Discard<0/Hand> | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BELL, INVITE, MAD, WIND, DENY, COUNT, TRADE], &[]),
        1122,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn answer(s: &mut Script, yes: bool) {
    assert_eq!(s.who(), A);
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    assert!(s.has(|_, o| matches!(o,OptionDesc::PayCost{cost} if cost.discard_hand)));
    s.pick("payment", |_, o| {
        if yes {
            matches!(o, OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    })
    .keep_graveyard_order();
}
#[test]
fn an_empty_hand_is_payable_but_declining_is_allowed() {
    for yes in [false, true] {
        let mut sc = setup();
        let bell = sc.card(A, Battlefield, "Test Mist Bell");
        sc.card(A, Hand, "Test Mist Invite");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(bell)).join(" ");
        assert!(
            text.contains("you may discard your hand. If you do, draw two cards"),
            "{text}"
        );
        s.cast("Test Mist Invite").pass_all().pass_all();
        assert!(s.st.zones.hands[0].is_empty());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            answer(g, yes);
            assert_eq!(g.st.player(A).drawn_this_turn, if yes { 2 } else { 0 });
            assert_eq!(g.st.zones.graveyards[0].len(), 1);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn payment_uses_the_current_hand_and_a_replacement_does_not_undo_it() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Mist Bell");
    sc.cards(
        A,
        Hand,
        &[
            "Test Mist Invite",
            "Test Mist Rush",
            "Test Mist Wind",
            "Island",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Invite").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Mist Wind").pass_all().pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 3);
    answer(&mut s, true);
    assert!(s.find(A, Exile, "Test Mist Rush").is_some());
    assert!(s.find(A, Graveyard, "Island").is_some());
    assert!(s.find(A, Graveyard, "Forest").is_some());
    assert_eq!(s.st.zones.hands[0].len(), 2);
    assert_eq!(s.st.player(A).drawn_this_turn, 3);
    assert_eq!(
        s.st.stack.len(),
        1,
        "the madness trigger waits until after the draws"
    );
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::UnlessPaid {
            player: A,
            paid: true,
            ..
        }
    )));
}
#[test]
fn the_target_spells_controller_can_discard_an_empty_or_nonempty_hand_to_save_it() {
    for (n, yes) in [(0, true), (2, true), (2, false)] {
        let mut sc = setup();
        sc.card(A, Hand, "Test Mist Wind");
        for _ in 0..n {
            sc.card(A, Hand, "Island");
        }
        sc.cards(B, Hand, &["Test Mist Toll", "Mountain"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Mist Wind");
        let spell = s.st.stack[0].id;
        s.pass()
            .cast("Test Mist Toll")
            .target_object(spell)
            .pass_all();
        answer(&mut s, yes);
        assert_eq!(s.st.zones.hands[1].len(), 1);
        assert_eq!(s.st.zones.hands[0].len(), if yes { 0 } else { n });
        assert_eq!(s.st.stack.len(), usize::from(yes));
        if yes {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).drawn_this_turn, u32::from(yes));
    }
}
#[test]
fn a_trigger_counts_spells_cast_in_response_before_the_payment() {
    let mut sc = setup();
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Ending Mist");
    sc.cards(A, Hand, &["Test Mist Wind", "Test Mist Wind"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Wind").pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    s.cast("Test Mist Wind").pass_all().pass_all();
    answer(&mut s, true);
    assert_eq!(s.st.player(A).drawn_this_turn, 4);
    assert_eq!(s.st.zones.hands[0].len(), 2);
}
#[test]
fn unsupported_mixed_costs_and_other_hand_spellings_stay_blocked() {
    for invalid in [
        BELL.replace("Discard<1/Hand>", "Discard<1/Hand> Discard<1/Card>"),
        BELL.replace("Discard<1/Hand>", "Discard<1/Hand> PayLife<1>"),
        BELL.replace("Discard<1/Hand>", "Discard<1/Hand.YouCtrl>"),
        DENY.replace("Discard<0/Hand>", "Discard<0/Hand> T"),
        TRADE.replace("Discarded$Amount", "Discarded$Amount/Plus.1"),
        TRADE.replace("Discard<1/Hand>", "Discard<1/Card>"),
        TRADE.replace("NumCards$ N", "NumCards$ N | Defined$ Opponent"),
        TRADE.replace("NumCards$ N", "NumCards$ N | SubAbility$ Refresh"),
        TRADE.replace("AB$ Draw | Cost$ Discard<1/Hand>", "DB$ Draw"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
#[test]
fn count_only_this_payment_even_with_a_madness_destination() {
    let mut sc = setup();
    sc.turn(A, Step::PostcombatMain);
    let id = sc.card(A, Battlefield, "Test Fresh Mist");
    sc.cards(
        A,
        Hand,
        &[
            "Test Mist Rush",
            "Test Mist Wind",
            "Island",
            "Test Mist Invite",
        ],
    );
    sc.card(B, Hand, "Mountain");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("you may discard your hand. If you do, draw that many cards"),
        "{text}"
    );
    s.pass_all().cast("Test Mist Invite").pass_all().pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 3);
    let saved = save_json(&s.st);
    let mut decline = Script::new(load_json(&saved).unwrap());
    answer(&mut decline, false);
    assert_eq!(decline.st.zones.hands[0].len(), 3);
    assert_eq!(decline.st.player(A).drawn_this_turn, 0);
    let mut replay = Script::new(load_json(&saved).unwrap());
    for t in [&mut s, &mut replay] {
        answer(t, true);
        assert_eq!(t.st.player(A).drawn_this_turn, 3);
        assert!(t.find(A, Exile, "Test Mist Rush").is_some());
        assert_eq!(t.st.zones.hands[0].len(), 3);
        assert_eq!(t.st.zones.hands[1].len(), 1);
        assert_eq!(t.st.stack.len(), 1);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn earlier_discards_do_not_increase_a_later_payment() {
    let mut sc = setup();
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Fresh Mist");
    sc.card(A, Battlefield, "Test Mist Bell");
    sc.cards(A, Hand, &["Test Mist Invite", "Island", "Island", "Island"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Invite").pass_all().pass_all();
    answer(&mut s, true);
    assert_eq!(s.st.zones.hands[0].len(), 2);
    s.pass_all().pass_all();
    answer(&mut s, true);
    assert_eq!(s.st.zones.hands[0].len(), 2);
    assert_eq!(s.st.player(A).drawn_this_turn, 4);
}
#[test]
fn an_empty_hand_yields_zero_and_a_draw_limit_does_not_stop_the_payment() {
    let cap = "Name:Test Mist Cap\nManaCost:1\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
    for n in [0, 1, 4] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[TRADE, cap], &[]),
            1165,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(A, Step::PostcombatMain);
        sc.card(A, Battlefield, "Test Fresh Mist");
        sc.card(B, Battlefield, "Test Mist Cap");
        for _ in 0..n {
            sc.card(A, Hand, "Island");
        }
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        answer(&mut s, true);
        assert_eq!(s.st.zones.graveyards[0].len(), n);
        assert_eq!(s.st.zones.hands[0].len(), n.min(1));
    }
}

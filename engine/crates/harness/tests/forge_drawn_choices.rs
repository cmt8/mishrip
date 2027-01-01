//! D-338. See docs/rules-notes/d338-drawn-cards.md. Invented cards only.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ARCHIVE: &str = "Name:Test Ledger\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ Draw | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Collect | TriggerDescription$ You may draw two cards. If you do, choose cards drawn this turn.\n\
SVar:Collect:AB$ ChooseCard | Cost$ Draw<2/You> | ChoiceZone$ Hand | Choices$ Card.YouOwn+DrawnThisTurn | Amount$ 2 | Mandatory$ True | SubAbility$ Process\n\
SVar:Process:DB$ RepeatEach | RepeatCards$ Card.ChosenCard | Zone$ Hand | ChooseOrder$ True | RepeatSubAbility$ Decide | SubAbility$ End\n\
SVar:Decide:DB$ ChangeZone | Origin$ Hand | Destination$ Library | ChangeType$ Card.ChosenCard | UnlessCost$ PayLife<4> | Mandatory$ True | UnlessPayer$ TriggeredPlayer | NoReveal$ True\n\
SVar:End:DB$ Cleanup | ClearChosenCard$ True\nOracle:At the beginning of your draw step, you may draw two cards. If you do, choose cards drawn this turn and pay life or put them on top of your library.";
const READ: &str = "Name:Test Notebook\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const TAKE: &str = "Name:Test Interceptor\nManaCost:U\nTypes:Creature Bird\nPT:1/2\n\
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ Opponent | NotFirstCardInDrawStep$ True | ReplaceWith$ Take | Description$ Text.\n\
SVar:Take:DB$ Draw | NumCards$ 1 | Defined$ You\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ARCHIVE, READ, TAKE], &[]),
        338,
    );
    sc.turn(A, Step::Upkeep);
    sc.st.turn.turn_number = 3;
    sc.card(A, Battlefield, "Test Ledger");
    sc.card(A, Hand, "Swamp");
    sc.library(A, "Forest", 8);
    sc.library(B, "Island", 8);
    sc
}
fn offer(s: &mut Script, accept: bool) {
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("choose draw", |_, o| {
        matches!(o, OptionDesc::Accept) == accept
    });
}
fn cards(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::Card { card } = o {
                Some(*card)
            } else {
                None
            }
        })
        .collect()
}
fn pay(s: &mut Script, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayForDrawn);
    assert_eq!(s.who(), A);
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick("pay or put back", |_, o| {
        matches!(o, OptionDesc::PayCost { .. }) == yes
    });
}
fn choose(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::OrderDrawn);
    s.respond(Response::Order(vec![0, 1]));
}

#[test]
fn prior_draws_count_other_cards_stay_private_and_last_processed_is_on_top() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Notebook");
    let previous = sc.card(A, Hand, "Mountain");
    let arrived = &mut sc.st.objects.get_mut(&previous).unwrap().arrived;
    arrived.turn = 2;
    arrived.drawn = true;
    let mut s = Script::new(sc.build());
    s.cast("Test Notebook").pass_all();
    let before = *s.st.zones.hands[A.index()].last().unwrap();
    offer(&mut s, true);
    assert_eq!(s.st.player(A).drawn_this_turn, 4);
    assert!(player_view(&s.st, B).decision.is_none());
    let eligible = cards(&s);
    assert_eq!(eligible.len(), 4);
    assert_eq!(eligible[0], before);
    assert!(!eligible.contains(&previous));
    assert!(!eligible.contains(&s.find(A, Hand, "Swamp").unwrap()));
    let identities = eligible
        .iter()
        .map(|&o| s.st.object(o).card_instance)
        .collect::<Vec<_>>();
    s.respond(Response::Pick(vec![0, 2]));
    assert_eq!(cards(&s), [eligible[0], eligible[2]]);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(cards(&s), [eligible[2]]);
    pay(&mut s, false);
    assert_eq!(cards(&s), [eligible[0]]);
    s.st = load_json(&save_json(&s.st)).unwrap();
    pay(&mut s, false);
    let top = s.st.zones.libraries[A.index()]
        .iter()
        .rev()
        .take(2)
        .map(|&o| s.st.object(o).card_instance)
        .collect::<Vec<_>>();
    assert_eq!(top, [identities[0], identities[2]]);
    assert_eq!(s.st.player(A).life, 40);
    assert!(!s.events.iter().any(|e| matches!(e, Event::Revealed { .. })));
}

#[test]
fn each_payment_checks_the_remaining_life() {
    for start in [6, 40] {
        let mut sc = scene();
        sc.life(A, start);
        let mut s = Script::new(sc.build());
        offer(&mut s, true);
        choose(&mut s);
        pay(&mut s, true);
        if start == 40 {
            pay(&mut s, true);
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).life, if start == 40 { 32 } else { 2 });
        assert_eq!(
            s.st.zones.hands[A.index()].len(),
            if start == 40 { 4 } else { 3 }
        );
    }
}

#[test]
fn replacing_both_optional_draws_still_requires_a_decision_on_the_turn_draw() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Interceptor");
    let mut s = Script::new(sc.build());
    offer(&mut s, true);
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert_eq!(s.st.player(B).drawn_this_turn, 2);
    assert_eq!(cards(&s), [s.find(A, Hand, "Forest").unwrap()]);
    pay(&mut s, false);
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    assert!(s.find(A, Hand, "Swamp").is_some());
}

#[test]
fn declining_leaves_the_normal_draw_alone() {
    let mut s = Script::new(scene().build());
    offer(&mut s, false);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
}

#[test]
fn require_a_closed_loop_with_the_correct_cards_payer_and_hidden_destination() {
    for bad in [
        ARCHIVE.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
        ARCHIVE.replace("ChooseOrder$ True", "ChooseOrder$ False"),
        ARCHIVE.replace("UnlessPayer$ TriggeredPlayer", "UnlessPayer$ Opponent"),
        ARCHIVE.replace("PayLife<4>", "PayLife<0>"),
        ARCHIVE.replace("ChoiceZone$ Hand", "ChoiceZone$ Graveyard"),
        ARCHIVE.replace("Card.YouOwn+DrawnThisTurn", "Card.YouOwn"),
        ARCHIVE.replace("NoReveal$ True", "NoReveal$ False"),
        ARCHIVE.replace("NoReveal$ True", "NoReveal$ True | LibraryPosition$ -1"),
        ARCHIVE.replace("ValidPlayer$ You", "ValidPlayer$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

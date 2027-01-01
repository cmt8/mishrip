//! D-2133. CR 101.4a–b, 305.4, 608.2c and 614.6.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, client::Seat, seat_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Twilight Cartographer";
const OFFER: &str = "Name:Test Twilight Cartographer\nManaCost:3\nTypes:Creature Scout\nPT:3/1\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Start | TriggerDescription$ Text.\n\
SVar:Start:DB$ Draw | Defined$ You | NumCards$ 1 | SubAbility$ Offer\n\
SVar:Offer:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | DefinedPlayer$ Player | ChangeNum$ 1 | RememberChanged$ True | SubAbility$ Rest\n\
SVar:Rest:DB$ Draw | Defined$ OppNonRememberedOwner | SubAbility$ Clean\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\n\
Oracle:Each player may put a land card from their hand onto the battlefield.";
const TREE: &str =
    "Name:Test Root Scout\nManaCost:no cost\nTypes:Land Creature Treefolk\nPT:2/2\nOracle:";
const GUARD: &str = "Name:Test Moon Watcher\nManaCost:3\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Battlefield | ValidCard$ Creature.!token+!wasCast | ReplaceWith$ Away | Description$ Text.\n\
SVar:Away:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True\nOracle:Text.";
const WATCH: &str = "Name:Test Fork Chime\nManaCost:2\nTypes:Artifact\n\
T:Mode$ ChangesZoneAll | ValidCards$ Creature | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 3\nOracle:Whenever one or more creatures enter, you gain 3 life.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[OFFER, TREE, GUARD, WATCH], &[]),
        2133,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, NAME);
    sc
}
fn offer(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(s.kind(), ChoiceKind::OfferLand);
    s
}
fn choose(s: &mut Script, p: PlayerId, indices: &[usize]) {
    assert_eq!(s.kind(), ChoiceKind::OfferLand);
    assert_eq!(s.who(), p);
    s.respond(Response::Pick(indices.to_vec()));
}
fn hands(s: &Script) -> [usize; 3] {
    [A, B, C].map(|p| s.st.zones.hands[p.index()].len())
}

#[test]
fn first_draw_can_supply_the_land_and_later_choosers_see_only_an_intention() {
    let mut sc = scene();
    sc.cards(B, Hand, &["Island", "Test Moon Watcher", "Test Root Scout"]);
    sc.card(C, Hand, "Island");
    let mut s = offer(sc);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("each opponent who didn't draws a card"),
        "{text}"
    );
    assert!(s.find(A, Hand, "Forest").is_some());
    choose(&mut s, A, &[0]);
    assert!(
        !s.has(|s, o| matches!(o,OptionDesc::Card {card} if s.name(*card)=="Test Moon Watcher"))
    );
    choose(&mut s, B, &[1]);
    assert_eq!(hands(&s), [1, 3, 1]);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    assert_eq!(
        seat_view(&s.st, Seat::Player(C)).public_choices,
        vec![(A, vec![]), (B, vec![])]
    );
    assert!(seat_view(&s.st, Seat::Player(B)).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        choose(g, C, &[]);
        assert_eq!(hands(g), [0, 2, 2]);
        assert_eq!(g.count(|e| matches!(e, Event::Revealed { .. })), 2);
        assert!(g.find(A, Battlefield, "Forest").is_some());
        assert!(g.find(B, Battlefield, "Test Root Scout").is_some());
        assert!(g.find(C, Hand, "Island").is_some());
        assert_eq!(g.st.player(A).lands_played_this_turn, 0);
        assert_eq!(g.st.player(B).lands_played_this_turn, 0);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn no_opponent_has_a_land_and_the_controller_declines() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Moon Watcher");
    let mut s = offer(sc);
    choose(&mut s, A, &[]);
    assert_eq!(hands(&s), [1, 2, 1]);
    assert_eq!(s.st.stack.len(), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
}

#[test]
fn two_opposing_lands_are_one_entry_group() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Fork Chime");
    for p in [B, C] {
        sc.card(p, Hand, "Test Root Scout");
    }
    let mut s = offer(sc);
    choose(&mut s, A, &[]);
    choose(&mut s, B, &[0]);
    choose(&mut s, C, &[0]);
    assert_eq!(hands(&s), [1, 0, 0]);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn only_an_actual_entry_excludes_an_opponent_from_the_later_draw() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Moon Watcher");
    sc.card(B, Hand, "Test Root Scout");
    sc.card(C, Hand, "Island");
    let mut s = offer(sc);
    choose(&mut s, A, &[]);
    choose(&mut s, B, &[0]);
    choose(&mut s, C, &[0]);
    assert!(s.find(B, Exile, "Test Root Scout").is_some());
    assert!(s.find(C, Battlefield, "Island").is_some());
    assert_eq!(hands(&s), [1, 1, 0]);
}

#[test]
fn no_other_end_step_and_no_unsupported_choice_or_fallback() {
    let mut sc = scene();
    sc.turn(B, Step::PostcombatMain);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(hands(&s), [0; 3]);
    for bad in [
        OFFER.replace("player may put", "player puts"),
        OFFER.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        OFFER.replace("ChangeType$ Land", "ChangeType$ Basic"),
        OFFER.replace("OppNonRememberedOwner", "Opponent"),
        OFFER.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        OFFER.replace("DefinedPlayer$ Player", "DefinedPlayer$ Opponent"),
        OFFER.replace("ChangeNum$ 1", "ChangeNum$ 1 | Tapped$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

//! CR 111.6–8. Inspect the interval between a zone change and the next SBA.
use engine_core::{
    GameConfig, GameState, ObjectId, PlayerId,
    actions::{ActionResult, GameAction, execute, move_object},
    player_view,
    players::library_top,
    testing::Scenario,
    zones::{LibraryPosition::*, Zone::*},
};
use harness::{forge_test_catalog, load_json, save_json};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
fn layer(cards: usize) -> (GameState, ObjectId) {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&[], &[]), 2538);
    sc.library(A, "Island", cards);
    let id = sc.card(A, Battlefield, "Island");
    sc.st.objects.get_mut(&id).unwrap().is_token = true;
    let mut st = sc.build();
    let token = move_object(&mut st, id, Library, Top, None);
    (st, token)
}
#[test]
fn the_card_under_a_token_is_drawn_and_the_token_does_not_move() {
    let (st, token) = layer(1);
    let real = st.zones.list(Library, A)[0];
    let mut st = load_json(&save_json(&st)).unwrap();
    for p in [A, B] {
        assert_eq!(player_view(&st, p).players[0].library_size, 1);
    }
    assert_eq!(library_top(&st, A), Some(real));
    let card = st.object(real).card_instance;
    let ActionResult::Drew(Some(drawn)) = execute(&mut st, GameAction::Draw { player: A }) else {
        panic!("draw a card")
    };
    assert_eq!(st.object(drawn).card_instance, card);
    assert_eq!(st.zones.list(Library, A), &[token]);
    assert_eq!(st.object(drawn).zone, Hand);
    assert_eq!(library_top(&st, A), None);
}
#[test]
fn an_empty_library_with_a_token_or_a_copy_is_still_empty() {
    for copy in [false, true] {
        let (mut st, token) = layer(0);
        if copy {
            let o = st.objects.get_mut(&token).unwrap();
            o.is_token = false;
            o.spell_copy = true;
        }
        assert_eq!(library_top(&st, A), None);
        assert_eq!(
            execute(&mut st, GameAction::Draw { player: A }),
            ActionResult::Drew(None)
        );
        assert_eq!(st.zones.list(Library, A), &[token]);
        assert!(st.player(A).drew_from_empty_library);
    }
}
#[test]
fn put_below_counts_real_cards_even_before_tokens_cease_to_exist() {
    let (mut st, token) = layer(3);
    let bottom = st.zones.list(Library, A)[0];
    let first = st.zones.list(Library, A)[2];
    let id = move_object(&mut st, bottom, Hand, Top, None);
    let new = move_object(&mut st, id, Library, Beneath(1), None);
    assert_eq!(st.zones.list(Library, A)[1..], [new, first, token]);
    for _ in 0..12 {
        execute(&mut st, GameAction::ShuffleBelow { player: A, keep: 1 });
        assert_eq!(library_top(&st, A), Some(first));
    }
}

const SEARCH:&str="Name:Test Lantern Dive
ManaCost:0
Types:Sorcery
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Library | LibraryPosition$ 0 | ValidTgts$ Creature | SubAbility$ Seek | SpellDescription$ Text.
SVar:Seek:DB$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True
Oracle:Text.";
const SCREEN: &str = "Name:Test Lantern Screen\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Player.Opponent | AddKeyword$ LimitSearchLibrary | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Lantern Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";

fn resolve(spell: &str, limited: bool) -> (harness::script::Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, SCREEN, FOX], &[]),
        2538,
    );
    sc.card(A, Hand, "Test Lantern Dive");
    sc.library(A, "Island", 5);
    let ids = sc.st.zones.list(Library, A).clone();
    let token = sc.card(A, Battlefield, "Test Lantern Fox");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    if limited {
        sc.card(B, Battlefield, "Test Lantern Screen");
    }
    let mut s = harness::script::Script::new(sc.build());
    s.cast("Test Lantern Dive").target_object(token).pass_all();
    (s, ids)
}
#[test]
fn the_top_four_search_includes_the_fourth_card_below_a_token_and_hides_it_from_the_opponent() {
    use engine_core::{ChoiceKind, OptionDesc};
    for limited in [false, true] {
        let (mut s, ids) = resolve(SEARCH, limited);
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        let offered = &ids[usize::from(limited)..];
        assert_eq!(s.options().len(), offered.len());
        assert!(s.st.zones.list(Library, A).len() > ids.len());
        let visible = player_view(&s.st, A);
        assert_eq!(visible.revealed.len(), offered.len());
        for &id in offered {
            assert!(s.options().contains(&OptionDesc::Card { card: id }));
            assert!(visible.revealed.iter().any(|v| v.id == id));
        }
        let public = player_view(&s.st, B);
        assert_eq!(public.players[0].library_size, 5);
        assert!(public.revealed.is_empty());
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick("the last available card", |_, o| {
            *o == OptionDesc::Card { card: offered[0] }
        });
        assert!(s.find(A, Hand, "Island").is_some());
        assert_eq!(s.st.zones.list(Library, A).len(), 4);
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn a_later_instruction_on_the_same_spell_draws_the_next_real_card() {
    let spell=SEARCH.replace("DB$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True","DB$ Draw | NumCards$ 1");
    let (s, ids) = resolve(&spell, false);
    assert!(s.find(A, Hand, "Island").is_some());
    assert_eq!(s.st.zones.list(Library, A), &ids[..4]);
    assert!(s.st.zones.battlefield.is_empty());
}

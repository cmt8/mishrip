//! CR 608.2f, 701.24. Distinct owners and two successive entry batches.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Apple Cart";
const CART:&str="Name:Test Apple Cart
ManaCost:0
Types:Sorcery
A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Shake | SubAbility$ First | SpellDescription$ Text.
SVar:Shake:DB$ ChangeZoneAll | ChangeType$ Permanent.RememberedPlayerOwn | Imprint$ True | Origin$ Battlefield | Destination$ Library | Shuffle$ True | SubAbility$ Show
SVar:Show:DB$ PeekAndReveal | Defined$ Remembered | PeekAmount$ Count | NoPeek$ True | RememberRevealed$ True | SubAbility$ Reset
SVar:Count:Imprinted$Amount
SVar:Reset:DB$ Cleanup | ClearImprinted$ True
SVar:First:DB$ ChangeZoneAll | ChangeType$ Artifact.IsRemembered,Creature.IsRemembered,Land.IsRemembered | Origin$ Library | Destination$ Battlefield | ForgetChanged$ True | SubAbility$ Second
SVar:Second:DB$ ChangeZoneAll | ChangeType$ Enchantment.IsRemembered | Origin$ Library | Destination$ Battlefield | ForgetChanged$ True | SubAbility$ End
SVar:End:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered | Origin$ Library | Destination$ Library | LibraryPosition$ -1 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const BIRD: &str =
    "Name:Test Apple Bird\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nK:Shroud\nOracle:Text.";
const AURA: &str =
    "Name:Test Apple Glow\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const LAMP: &str = "Name:Test Apple Lamp\nManaCost:1\nTypes:Artifact\nOracle:Text.";
const RUNE: &str = "Name:Test Apple Rune\nManaCost:1\nTypes:Enchantment\nOracle:Text.";
const DRAW: &str = "Name:Test Apple Harvest\nManaCost:1\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const HEAL: &str = "Name:Test Apple Rest\nManaCost:1\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CART, BIRD, AURA, LAMP, RUNE, DRAW, HEAL], &[]),
        seed,
    );
    sc.card(A, Hand, NAME);
    sc
}
fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    s
}
fn token(sc: &mut Scenario, p: PlayerId) -> ObjectId {
    let token = sc.card(p, Battlefield, "Test Apple Bird");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    token
}
fn shown(s: &Script, owner: PlayerId) -> Vec<ObjectId> {
    s.events
        .iter()
        .find_map(|e| match e {
            Event::Revealed { player, cards } if *player == owner => Some(cards.clone()),
            _ => None,
        })
        .unwrap_or_default()
}
fn restore(s: &mut Script) {
    s.st = load_json(&save_json(&s.st)).unwrap();
}
#[test]
fn stolen_permanents_go_home_before_the_aura_chooses_a_host() {
    let mut sc = scene(2537);
    let stolen = sc.card(B, Battlefield, "Test Apple Bird");
    sc.st.objects.get_mut(&stolen).unwrap().controller = A;
    let aura = sc.card(A, Battlefield, "Test Apple Glow");
    sc.attach(aura, stolen);
    sc.card(A, Battlefield, "Test Apple Lamp");
    sc.card(A, Battlefield, "Island");
    sc.card(A, Battlefield, "Test Apple Rune");
    sc.card(A, Battlefield, "Test Apple Bird");
    let mut s = start(sc);
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::AuraHost));
    assert_eq!((shown(&s, A).len(), shown(&s, B).len()), (5, 1));
    let theirs = s.find(B, Battlefield, "Test Apple Bird").unwrap();
    assert_ne!(theirs, stolen);
    assert_eq!(s.st.object(theirs).controller, B);
    assert!(s.find(A, Battlefield, "Island").is_some());
    assert!(s.find(A, Battlefield, "Test Apple Lamp").is_some());
    assert!(s.find(A, Battlefield, "Test Apple Rune").is_none());
    for p in [A, B] {
        assert_eq!(player_view(&s.st, p).revealed.len(), 2);
    }
    restore(&mut s);
    s.pick("shrouded host", |_, o| {
        *o == OptionDesc::Card { card: theirs }
    });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let new = s.find(A, Battlefield, "Test Apple Glow").unwrap();
    assert_eq!(s.st.object(new).attached_to, Some(theirs));
    assert!(s.find(A, Battlefield, "Test Apple Rune").is_some());
    assert!(player_view(&s.st, B).revealed.is_empty());
}
#[test]
fn count_a_redirected_commander_without_revealing_it() {
    let mut sc = scene(9);
    sc.commander(B, Battlefield, "Test Apple Bird");
    let lamp = sc.card(B, Library, "Test Apple Lamp");
    let mut s = start(sc);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
    restore(&mut s);
    s.pick("return", |_, o| *o == OptionDesc::Accept);
    assert_eq!(shown(&s, B), [lamp]);
    assert!(s.find(B, Command, "Test Apple Bird").is_some());
    assert!(s.find(B, Battlefield, "Test Apple Lamp").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 2);
}
#[test]
fn a_token_counts_but_is_never_a_card_and_an_unattachable_aura_goes_on_the_bottom() {
    for seed in 0..8 {
        let mut sc = scene(seed);
        token(&mut sc, A);
        let aura = sc.card(A, Library, "Test Apple Glow");
        let s = start(sc);
        assert_eq!(shown(&s, A), [aura]);
        assert_eq!(s.st.zones.list(Library, A), &[aura]);
        assert!(s.st.zones.battlefield.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::LibraryArranged {
                    player: A,
                    bottom: 1,
                    ..
                }
            )),
            1
        );
    }
}
#[test]
fn an_empty_battlefield_still_shuffles_each_library_once() {
    let mut sc = scene(10);
    sc.card(B, PhasedOut, "Test Apple Bird");
    sc.library(A, "Island", 2);
    sc.library(B, "Island", 2);
    let s = start(sc);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    for p in [A, B] {
        assert_eq!(
            s.count(|e| matches!(e,Event::Shuffled{player} if *player==p)),
            1
        );
    }
    assert!(s.st.zones.battlefield.is_empty());
    assert_eq!(s.st.zones.phased_out.len(), 1);
}
#[test]
fn bottom_orders_are_chosen_in_turn_order_while_all_reveals_keep_their_original_order() {
    let mut sc = scene(6);
    for p in [A, B] {
        token(&mut sc, p);
        token(&mut sc, p);
        sc.card(p, Library, "Test Apple Harvest");
        sc.card(p, Library, "Test Apple Rest");
    }
    let mut s = start(sc);
    let a = shown(&s, A);
    let b = shown(&s, B);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderBottom, A));
    assert_eq!((a.len(), b.len()), (2, 2));
    let original = s.st.zones.libraries.clone();
    let visible = |s: &Script| {
        player_view(&s.st, B)
            .revealed
            .into_iter()
            .map(|o| o.id)
            .collect::<Vec<_>>()
    };
    let public = visible(&s);
    assert_eq!(public.len(), 4);
    restore(&mut s);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderBottom, B));
    assert_eq!(visible(&s), public);
    assert_eq!(s.st.zones.libraries, original);
    assert_eq!(s.count(|e| matches!(e, Event::LibraryArranged { .. })), 0);
    restore(&mut s);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.list(Library, A), &a);
    assert_eq!(s.st.zones.list(Library, B), &[b[1], b[0]]);
    assert!(visible(&s).is_empty());
}
#[test]
fn reject_semantic_near_misses() {
    for (old, new) in [
        ("RepeatPlayers$ Player", "RepeatPlayers$ Opponent"),
        ("RememberedPlayerOwn", "RememberedPlayerCtrl"),
        ("Shuffle$ True", "Shuffle$ False"),
        ("Imprinted$Amount", "Remembered$Amount"),
        ("ClearImprinted$ True", "ClearImprinted$ False"),
        ("NoPeek$ True", "NoPeek$ False"),
        ("Artifact.IsRemembered,", ""),
        ("Enchantment.IsRemembered", "Enchantment"),
        ("LibraryPosition$ -1", "LibraryPosition$ 0"),
        (
            "ClearRemembered$ True",
            "ClearRemembered$ True | Draw$ True",
        ),
    ] {
        let card = CART.replace(old, new);
        assert!(!forge_test_blockers(&card).is_empty(), "{old}");
    }
}

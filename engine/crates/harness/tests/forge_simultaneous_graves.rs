//! D-2522. Physical cards in simultaneous graveyard batches.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, objects::MergedPart,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Test Hill Fox";
const BAT: &str = "Test Hill Bat";
const KEY: &str = "Test Hill Key";
const WIPE: &str = "Test Clear Ridge";
const DAMAGE: &str = "Test Frost Ridge";
const STONE: &str = "Test Hill Lion";
const CARDS: &[&str] = &[
    "Name:Test Hill Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:",
    "Name:Test Hill Bat\nManaCost:1\nTypes:Creature Bat\nPT:1/2\nOracle:",
    "Name:Test Hill Key\nManaCost:1\nTypes:Artifact Creature Golem\nPT:1/1\nOracle:",
    "Name:Test Hill Lion\nManaCost:3\nTypes:Creature Cat\nPT:3/3\nK:Indestructible\nOracle:Indestructible",
    "Name:Test Clear Ridge\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SubAbility$ Paid | SpellDescription$ Text.\nSVar:Paid:DB$ GainLife | LifeAmount$ 1\nOracle:Text.",
    "Name:Test Frost Ridge\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidCards$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.",
    "Name:Test Key Vault\nManaCost:2\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Artifact | ReplaceWith$ Gone | Description$ Text.\nSVar:Gone:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.",
];

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(CARDS, &[]),
        2522,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(B, Step::PrecombatMain);
    sc.cards(B, Hand, &[WIPE, DAMAGE]);
    sc
}

fn names(s: &Script, p: PlayerId) -> Vec<String> {
    s.st.zones
        .list(Graveyard, p)
        .iter()
        .map(|&id| s.name(id))
        .collect()
}

#[test]
fn cr_404_3_owners_choose_in_apnap_order_before_the_next_instruction() {
    let mut sc = scene();
    for p in [A, B, C] {
        sc.card(p, Graveyard, "Forest");
        sc.cards(p, Battlefield, &[FOX, BAT]);
    }
    let mut s = Script::new(sc.build());
    s.cast(WIPE).pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Order(vec![0, 0])).is_err());
    assert_eq!(hash, s.st.state_hash());
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        for p in [B, C, A] {
            assert_eq!((game.kind(), game.who()), (ChoiceKind::OrderGraveyard, p));
            assert_eq!(game.st.player(B).life, 40);
            assert_eq!(game.options().len(), 2);
            for other in [A, B, C] {
                assert_eq!(player_view(&game.st, other).decision.is_some(), p == other);
            }
            assert!(
                game.options()
                    .iter()
                    .all(|o| matches!(o, OptionDesc::Card{card} if game.st.object(*card).owner==p))
            );
            game.respond(Response::Order(vec![1, 0]));
        }
        assert_eq!(game.kind(), ChoiceKind::Priority);
        assert_eq!(game.st.player(B).life, 41);
        assert_eq!(names(game, A), ["Forest", BAT, FOX]);
        assert_eq!(names(game, B), ["Forest", BAT, FOX, WIPE]);
        assert_eq!(names(game, C), ["Forest", BAT, FOX]);
        for viewer in [A, B, C] {
            for player in player_view(&game.st, viewer).players {
                let seen: Vec<_> = player.graveyard.iter().map(|o| o.id).collect();
                assert_eq!(&seen, game.st.zones.list(Graveyard, player.id));
            }
        }
        game.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    assert_eq!(s.count(|e| matches!(e, Event::GraveyardOrdered { .. })), 3);
}

#[test]
fn cr_111_6_and_614_6_only_actual_cards_count_in_their_owners_graveyard() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Key Vault");
    sc.cards(A, Battlefield, &[FOX, KEY, STONE]);
    let stolen = sc.card(A, Battlefield, BAT);
    sc.st.objects.get_mut(&stolen).unwrap().controller = C;
    let token = sc.card(A, Battlefield, FOX);
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    sc.card(B, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    s.cast(WIPE).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderGraveyard, A));
    assert!(s.find(A, Exile, KEY).is_some());
    assert!(s.find(A, Battlefield, STONE).is_some());
    assert_eq!(s.options().len(), 2);
    let mut order = Vec::new();
    for name in [BAT, FOX] {
        let pos=s.options().iter().position(|o| matches!(o,OptionDesc::Card{card} if !s.st.object(*card).is_token && s.name(*card)==name)).unwrap();
        order.push(pos);
    }
    s.respond(Response::Order(order));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(names(&s, A), [BAT, FOX]);
    s.st.check_invariants().unwrap();
}

#[test]
fn cr_704_3_simultaneous_lethal_damage_has_one_order_before_commander_choices() {
    let mut sc = scene();
    sc.commander(A, Battlefield, FOX);
    sc.card(A, Battlefield, BAT);
    let mut s = Script::new(sc.build());
    s.cast(DAMAGE).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderGraveyard, A));
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(names(&s, A), [FOX, BAT]);
    s.pick("command", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Command, FOX).is_some());
    assert_eq!(names(&s, A), [BAT]);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn cr_731_3a_other_cards_and_owners_share_the_same_ordering_pass() {
    for other_owner in [A, B] {
        let mut sc = scene();
        let top = sc.card(A, Battlefield, FOX);
        let under = sc.card(A, Battlefield, BAT);
        sc.card(other_owner, Battlefield, KEY);
        if other_owner == B {
            sc.card(B, Battlefield, FOX);
        }
        let mut st = sc.build();
        let part = MergedPart::of(st.object(under));
        st.zones.battlefield.retain(|id| *id != under);
        st.objects.remove(&under);
        st.objects.get_mut(&top).unwrap().merged.push(part);
        st.check_invariants().unwrap();
        let mut s = Script::new(st);
        s.cast(WIPE).pass_all();
        assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
        if other_owner == A {
            // The other card can go between the parts of this one.
            assert_eq!(s.options().len(), 3);
            s.respond(Response::Order(vec![1, 2, 0]));
            assert_eq!(names(&s, A), [BAT, KEY, FOX]);
        } else {
            // Active player B orders two separate cards before A orders
            // the two cards of the merged permanent.
            assert_eq!(s.who(), B);
            s.respond(Response::Order(vec![0, 1]));
            assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderGraveyard, A));
            s.respond(Response::Order(vec![1, 0]));
            assert_eq!(names(&s, A), [BAT, FOX]);
            assert_eq!(names(&s, B), [KEY, FOX, WIPE]);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.st.check_invariants().unwrap();
    }
}

#[test]
fn cr_614_6_no_order_when_replacements_leave_one_card_and_a_token() {
    let mut sc = scene();
    sc.card(C, Battlefield, "Test Key Vault");
    sc.cards(A, Battlefield, &[FOX, KEY]);
    let token = sc.card(A, Battlefield, BAT);
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    let mut s = Script::new(sc.build());
    s.cast(WIPE).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(names(&s, A), [FOX]);
    assert!(s.find(A, Exile, KEY).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::GraveyardOrdered { .. })), 0);
}

//! D-2468. CR 118.9, 305.1–2, 400.7, 406.3–4, 607.2a, 611.2c, 701.20e.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    player_view, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Hill Ranger";
const HOST: &str = "Name:Test Hill Ranger\nManaCost:0\nTypes:Creature Scout\nPT:1/2\nK:Haste\n\
T:Mode$ ChangesZone | Origin$ Any | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Store\n\
SVar:Store:DB$ Dig | Defined$ Opponent | ExileFaceDown$ True | WithMayLook$ True | ChangeNum$ All | DigNum$ 1 | DestinationZone$ Exile\n\
A:AB$ Charm | Cost$ T Sac<1/Artifact> | Choices$ Open,Drain\n\
SVar:Open:DB$ Effect | StaticAbilities$ OneUse | SpellDescription$ Text.\n\
SVar:OneUse:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.ExiledWithEffectSource | MayPlayLimit$ 1 | MayPlayWithoutManaCost$ True | MayPlay$ True\n\
SVar:Drain:DB$ LoseLife | Defined$ Opponent | LifeAmount$ 3 | SubAbility$ Refill | SpellDescription$ Text.\n\
SVar:Refill:DB$ GainLife | Defined$ You | LifeAmount$ 4\nOracle:You may play a card without paying its mana cost.";
const ROCK: &str = "Name:Test Hill Stone\nManaCost:0\nTypes:Artifact\nOracle:Text.";
const SPELL: &str = "Name:Test Hill Gather\nManaCost:7 U\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
const FEE: &str = "Name:Test Hill Price\nManaCost:6 W\nTypes:Instant\nA:SP$ GainLife | Cost$ 6 W Sac<1/Artifact> | LifeAmount$ 6\nOracle:Text.";
const KILL: &str = "Name:Test Hill Drop\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const TAKE: &str = "Name:Test Hill Wind\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature\nOracle:Text.";
const REFRESH: &str = "Name:Test Hill Gust\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Creature\nOracle:Text.";
const SORCERY: &str = "Test Hill Gather";
const PRICE: &str = "Test Hill Price";
const STONE: &str = "Test Hill Stone";
fn scene(b: &str, c: &str) -> Scenario {
    assert_eq!(forge_test_blockers(HOST), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HOST, ROCK, SPELL, FEE, KILL, TAKE, REFRESH], &[]),
        2468,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 6);
    for (p, top) in [(B, b), (C, c)] {
        if !top.is_empty() {
            sc.library(p, "Forest", 6);
            sc.card(p, Library, top);
        }
    }
    sc.cards(A, Hand, &[NAME, "Test Hill Gust", "Test Hill Drop"]);
    sc.card(A, Battlefield, STONE);
    sc
}
fn enter(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().pass_all();
    s
}
fn activate(s: &mut Script, mode: u8) {
    s.activate(NAME).mode(mode).pay();
    if s.has(|_, o| matches!(o, OptionDesc::Card { .. })) {
        s.pick(
            "stone",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==STONE),
        )
        .pay();
    }
}
fn land(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ExileChoiceLand { .. }))
}
fn only_a(s: &Script) {
    assert!(
        player_view(&s.st, A)
            .exile
            .iter()
            .all(|o| o.underneath.is_some())
    );
    for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
        assert!(
            seat_view(&s.st, seat)
                .exile
                .iter()
                .all(|o| o.underneath.is_none())
        );
    }
}
fn id(s: &Script) -> ObjectId {
    s.find(A, Battlefield, NAME).unwrap()
}
#[test]
fn private_look_then_one_free_land_or_spell_survives_source_departure() {
    let mut s = enter(scene(SORCERY, "Island"));
    let text = rules_text(s.st.card_def(id(&s))).join(" ").to_lowercase();
    assert!(
        text.contains("opponent")
            && text.contains("face down")
            && text.contains("without paying")
            && text.contains("turn"),
        "{text}"
    );
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(
        s.count(|e| matches!(e,Event::LookedAt{player:A,cards} if cards.len()==2)),
        1
    );
    assert!(!land(&s) && !s.can_cast_with(SORCERY));
    only_a(&s);
    activate(&mut s, 0);
    assert!(s.find(A, Graveyard, STONE).is_some());
    assert!(s.st.object(id(&s)).tapped);
    s.cast("Test Hill Drop").target(NAME).pass_all().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    only_a(&s);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    assert!(s.can_cast_with(SORCERY) && !s.can_cast(SORCERY) && land(&s));
    for choose_land in [true, false] {
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        if choose_land {
            g.play_face("Island");
            let island = g.find(C, Battlefield, "Island").unwrap();
            assert_eq!(g.st.object(island).controller, A);
            assert_eq!(g.st.player(A).lands_played_this_turn, 1);
        } else {
            g.cast_with(SORCERY).pay().pass_all();
            assert!(g.find(B, Graveyard, SORCERY).is_some());
            assert_eq!(g.st.player(A).life, 45);
        }
        assert_eq!(
            g.count(|e| matches!(e, Event::Revealed { player: A, .. })),
            1
        );
        assert_eq!(g.st.zones.exile.len(), 1);
        only_a(&g);
        assert!(!land(&g) && !g.can_cast_with(SORCERY));
    }
}
#[test]
fn second_mode_handles_empty_library_and_never_allows_play() {
    let mut s = enter(scene(SORCERY, ""));
    assert_eq!(s.st.zones.exile.len(), 1);
    only_a(&s);
    activate(&mut s, 1);
    s.pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [44, 37, 37]);
    assert!(!s.can_cast_with(SORCERY));
}
#[test]
fn mandatory_additional_cost_still_needs_another_artifact() {
    for spare in [false, true] {
        let mut sc = scene(PRICE, "Island");
        if spare {
            sc.card(A, Battlefield, STONE);
        }
        let mut s = enter(sc);
        activate(&mut s, 0);
        s.pass_all();
        assert_eq!(s.can_cast_with(PRICE), spare);
        if spare {
            s.cast_with(PRICE).pay();
            if s.has(|_, o| matches!(o, OptionDesc::Card { .. })) {
                s.respond(Response::Pick(vec![0]));
            }
            s.pay().pass_all();
            assert!(s.find(A, Battlefield, STONE).is_none());
            assert!(!land(&s));
            assert_eq!(s.st.player(A).life, 46);
        }
    }
}
#[test]
fn two_activations_pay_independently_and_respect_the_stack() {
    let mut sc = scene(SORCERY, "Island");
    sc.card(A, Battlefield, STONE);
    let mut s = enter(sc);
    activate(&mut s, 0);
    s.pass_all();
    s.cast("Test Hill Gust").target(NAME);
    assert!(!land(&s) && !s.can_cast_with(SORCERY));
    s.pass_all();
    activate(&mut s, 0);
    s.pass_all().cast_with(SORCERY).pay();
    assert!(!land(&s));
    s.pass_all();
    assert!(land(&s));
    s.play_face("Island");
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn control_change_does_not_reveal_the_group_or_leak_card_types() {
    let mut sc = scene(PRICE, "Island");
    sc.card(B, Hand, "Test Hill Wind");
    sc.cards(B, Battlefield, &[STONE, STONE]);
    let mut s = enter(sc);
    s.pass()
        .cast("Test Hill Wind")
        .target(NAME)
        .pass_all()
        .pass();
    assert_eq!(s.who(), B);
    activate(&mut s, 0);
    s.pass_all().pass();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Priority, B));
    only_a(&s);
    assert!(!s.can_cast_with(PRICE) && !land(&s));
}
#[test]
fn reject_ambiguous_visibility_limits_or_links() {
    for bad in [
        HOST.replace("WithMayLook$ True", "WithMayLook$ False"),
        HOST.replace("ExileFaceDown$ True", "ExileFaceDown$ False"),
        HOST.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        HOST.replace("Card.ExiledWithEffectSource", "Card.IsRemembered"),
        HOST.replace("DigNum$ 1", "DigNum$ 2"),
        HOST.replace(
            "StaticAbilities$ OneUse",
            "StaticAbilities$ OneUse | Duration$ Permanent",
        ),
        HOST.replace("Defined$ Opponent | Exile", "Defined$ You | Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_new_object_cannot_reuse_the_departed_sources_group() {
    let mut sc = scene(SORCERY, "Island");
    sc.card(A, Hand, NAME);
    let mut s = enter(sc);
    let old = s.st.zones.exile.clone();
    s.cast("Test Hill Drop")
        .target(NAME)
        .pass_all()
        .cast(NAME)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 4);
    only_a(&s);
    activate(&mut s, 0);
    s.pass_all();
    assert!(!s.can_cast_with(SORCERY));
    let lands = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ExileChoiceLand { card, .. } => Some(*card),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(lands.len(), 2);
    assert!(lands.iter().all(|id| !old.contains(id)));
    s.play_face("Forest");
    assert!(!land(&s));
    assert!(old.iter().all(|id| s.st.zones.exile.contains(id)));
}
#[test]
fn expiry_preserves_private_information_and_does_not_replenish_the_price() {
    let mut sc = scene(PRICE, "Island");
    sc.card(A, Battlefield, STONE);
    let mut s = enter(sc);
    activate(&mut s, 0);
    s.pass_all();
    assert!(s.can_cast_with(PRICE));
    for _ in 0..120 {
        if s.st.turn.active == B && s.kind() == ChoiceKind::Priority && s.who() == A {
            assert!(!s.can_cast_with(PRICE));
            only_a(&s);
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    panic!("missing priority in next turn");
}

#[test]
fn no_extra_land_play_but_spell_price_remains() {
    let mut sc = scene(SORCERY, "Island");
    let forest = sc.card(A, Hand, "Forest");
    let mut s = enter(sc);
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: forest });
    activate(&mut s, 0);
    s.pass_all();
    assert!(!land(&s) && s.can_cast_with(SORCERY));
}

//! D-481. Control and information are confined to actual searches of one's own library.
mod knowledge;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    client::Seat,
    objects::SpecialExile,
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SPY: &str = "Test Index Keeper";
const KEEPER: &str = "Name:Test Index Keeper\nManaCost:0\nTypes:Creature Human\nPT:2/2\n\
S:Mode$ Continuous | Affected$ Opponent | ControlOpponentsSearchingLibrary$ You | Description$ Text.\n\
R:Event$ Moved | ValidCard$ Card.OppOwn | FoundSearchingLibrary$ True | Origin$ Library | ReplaceWith$ Catch | ActiveZones$ Battlefield | Description$ Text.\n\
SVar:Catch:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | SubAbility$ Give\n\
SVar:Give:DB$ Effect | Duration$ Permanent | StaticAbilities$ Permit | RememberObjects$ ReplacedCard | ForgetOnMoved$ Exile\n\
SVar:Permit:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlayIgnoreColor$ True | Description$ Text.\nOracle:Text.";
const SEARCH: &str = "Test Index";
const FIND: &str = "Name:Test Index\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True | SpellDescription$ Text.\nOracle:Search your library for a card, put it into your hand, then shuffle.";
const TWO: &str = "Name:Test Index\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Creature | ChangeNum$ 2 | SpellDescription$ Text.\nOracle:Search your library for up to two creature cards, reveal them, put them into your hand, then shuffle.";
const ZONES: &str = "Name:Test Index\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Library | OriginAlternative$ Graveyard | Destination$ Hand | ChangeType$ Creature.YouOwn+cmcLE2 | SpellDescription$ Text.\nOracle:Search your library and/or graveyard for a creature card with mana value 2 or less, reveal it, and put it into your hand. If you search your library this way, shuffle.";
const OTHER: &str = "Name:Test Index\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Exile | ValidTgts$ Opponent | ChangeType$ Creature | ChangeNum$ 1 | IsCurse$ True | SpellDescription$ Text.\nOracle:Search target opponent's library for a creature card and exile it. Then that player shuffles.";
const EACH: &str = "Name:Test Index\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land.Basic | DefinedPlayer$ Player | Optional$ True | SpellDescription$ Text.\nOracle:Each player may search their library for a basic land card, put it onto the battlefield, then shuffle.";
const FOX: &str = "Name:Test Day Fox\nManaCost:R\nTypes:Creature Fox\nPT:2/1\nOracle:";
const WOLF: &str = "Name:Test Night Wolf\nManaCost:U\nTypes:Creature Wolf\nPT:1/2\nOracle:";
const REWARD: &str = "Name:Test Coal\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STRICT: &str = "Name:Test Salt\nManaCost:C\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Evict\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn game(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[spell, KEEPER, FOX, WOLF, REWARD, STRICT, RETURN], &[]),
        481,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, SEARCH);
    sc.card(B, Battlefield, SPY);
    sc
}

fn reload(s: &mut Script) {
    let hash = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), hash);
    s.st.check_invariants().unwrap();
}

fn pick(s: &mut Script, id: ObjectId) {
    s.pick("the found card", |_, o| *o == OptionDesc::Card { card: id });
}

fn grant(s: &Script, name: &str, player: PlayerId) -> ObjectId {
    let id = s.find(A, Exile, name).expect("found card in exile");
    assert_eq!(
        s.st.object(id).special_exile,
        Some(SpecialExile::SearchGrant { player })
    );
    id
}

#[test]
fn cr_724_4_two_private_views_only_one_decision_and_no_lingering_access() {
    for hit in [false, true] {
        let mut sc = game(TWO);
        let fox = sc.card(A, Library, "Test Day Fox");
        let hand = sc.card(A, Hand, "Test Night Wolf");
        let other = sc.card(C, Hand, "Test Coal");
        let mut s = Script::new(sc.build());
        assert!(player_view(&s.st, B).revealed.is_empty());
        s.cast(SEARCH).pass_all();
        assert_eq!(
            (s.kind(), s.who()),
            (ChoiceKind::ControlledSearch { owner: A }, B)
        );
        assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        reload(&mut s);
        for seat in [
            Seat::Player(A),
            Seat::Player(B),
            Seat::Player(C),
            Seat::Spectator,
        ] {
            let v = seat_view(&s.st, seat);
            knowledge::Model::new(&s.st, seat).check_view(&s.st, &v);
            assert_eq!(v.decision.is_some(), seat == Seat::Player(B));
            let shown = |id| v.revealed.iter().any(|o| o.id == id);
            assert!(!shown(other));
            assert_eq!(shown(hand), seat == Seat::Player(B));
            for &id in &s.st.zones.libraries[A.index()] {
                assert_eq!(shown(id), matches!(seat, Seat::Player(A | B)));
            }
        }
        if hit {
            pick(&mut s, fox);
            grant(&s, "Test Day Fox", B);
        } else {
            s.respond(Response::Pick(vec![]));
            assert!(s.st.zones.exile.is_empty());
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            1
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { player: B })),
            0
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { player: A, .. })),
            1
        );
        for p in [A, B, C] {
            assert!(player_view(&s.st, p).revealed.is_empty());
        }
    }
}

#[test]
fn cr_609_4b_ordinary_cast_with_flexible_color_only_for_the_card_even_after_departure() {
    for (name, can) in [("Test Coal", true), ("Test Salt", false)] {
        let mut sc = game(FIND);
        let card = sc.card(A, Library, name);
        sc.card(A, Hand, "Test Evict");
        sc.card(B, Battlefield, "Island");
        sc.card(B, Hand, "Test Coal");
        let mut s = Script::new(sc.build());
        s.cast(SEARCH).pass_all();
        assert_eq!(s.who(), B);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        pick(&mut s, card);
        let exile = grant(&s, name, B);
        assert_ne!(exile, card);
        assert!(!s.can_cast(name));
        s.cast("Test Evict").target(SPY).pass_all().pass();
        assert_eq!(s.who(), B);
        assert_eq!(s.can_cast(name), can);
        assert_eq!(
            s.options()
                .iter()
                .filter(|o| matches!(o,OptionDesc::CastSpell{card} if s.name(*card)=="Test Coal"))
                .count(),
            usize::from(can)
        );
        if can {
            reload(&mut s);
            s.cast(name).pay().pass_all();
            assert_eq!(s.st.player(B).life, 42);
            let spent = s.find(A, Graveyard, name).unwrap();
            assert_eq!(s.st.object(spent).special_exile, None);
        }
    }
}

#[test]
fn cr_724_1a_latest_controls_but_competing_exile_effects_are_chosen_per_card() {
    let mut sc = game(TWO);
    sc.card(C, Battlefield, SPY);
    sc.cards(A, Library, &["Test Day Fox", "Test Night Wolf"]);
    let mut s = Script::new(sc.build());
    s.cast(SEARCH).pass_all();
    assert_eq!(s.who(), C);
    s.respond(Response::Pick(vec![0, 1]));
    for player in [B, C] {
        let ChoiceKind::GrantSearch { card, owner: A } = s.kind() else {
            panic!("expected competing effects")
        };
        assert_eq!(s.who(), C);
        assert_eq!(
            s.name(card),
            if player == B {
                "Test Day Fox"
            } else {
                "Test Night Wolf"
            }
        );
        assert_ne!(player_view(&s.st, B).waiting, Some((C, s.kind())));
        assert!(player_view(&s.st, B).revealed.is_empty());
        reload(&mut s);
        s.pick("beneficiary", |_, o| *o == OptionDesc::Player { player });
    }
    grant(&s, "Test Day Fox", B);
    grant(&s, "Test Night Wolf", C);
}

#[test]
fn cr_701_23_only_actual_library_searches_include_other_zones() {
    for library in [false, true] {
        let mut sc = game(ZONES);
        let fox = sc.card(A, Graveyard, "Test Day Fox");
        let mut s = Script::new(sc.build());
        s.cast(SEARCH).pass_all();
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::SearchZones));
        assert!(player_view(&s.st, B).revealed.is_empty());
        if library {
            s.respond(Response::Pick(vec![0, 1]));
            assert_eq!(s.who(), B);
            pick(&mut s, fox);
            grant(&s, "Test Day Fox", B);
        } else {
            s.respond(Response::Pick(vec![1]));
            assert!(s.find(A, Hand, "Test Day Fox").is_some());
            assert!(s.st.zones.exile.is_empty());
        }
    }
}

#[test]
fn cr_724_2_searching_another_library_is_not_controlled() {
    let mut sc = game(OTHER);
    let id = sc.card(C, Library, "Test Night Wolf");
    let mut s = Script::new(sc.build());
    s.cast(SEARCH).target_player(C).pass_all();
    assert_eq!(s.who(), A);
    assert!(player_view(&s.st, B).revealed.is_empty());
    pick(&mut s, id);
    let exile = s.find(C, Exile, "Test Night Wolf").unwrap();
    assert_eq!(s.st.object(exile).special_exile, None);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::SearchedLibraryOf {
                player: A,
                owner: C
            }
        )),
        1
    );
}

#[test]
fn cr_701_23g_the_player_still_decides_whether_to_search() {
    let mut s = Script::new(game(EACH).build());
    s.cast(SEARCH).pass_all();
    for p in [A, B, C] {
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, p));
        assert!(player_view(&s.st, B).revealed.is_empty());
        if p == C {
            s.pick("no", |_, o| *o == OptionDesc::Decline);
        } else {
            s.pick("yes", |_, o| *o == OptionDesc::Accept);
            assert_eq!(
                (s.kind(), s.who()),
                (
                    if p == A {
                        ChoiceKind::ControlledSearch { owner: A }
                    } else {
                        ChoiceKind::SearchLibrary
                    },
                    B
                )
            );
            s.respond(Response::Pick(vec![0]));
        }
    }
    grant(&s, "Forest", B);
    assert!(s.find(B, Battlefield, "Forest").is_some());
    assert!(s.find(A, Battlefield, "Forest").is_none());
    assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 2);
}

#[test]
fn the_static_pair_and_the_whole_grant_are_required() {
    assert!(forge_test_blockers(KEEPER).is_empty());
    for (a, b) in [
        ("Opponent |", "Player |"),
        ("True | Origin$ Library", "False | Origin$ Library"),
        ("MayPlayIgnoreColor$ True", "MayPlayIgnoreColor$ False"),
        ("Origin$ All", "Origin$ Hand"),
        ("AffectedZone$ Exile", "AffectedZone$ Graveyard"),
        ("Duration$ Permanent", "Duration$ EndOfTurn"),
        ("Card.OppOwn", "Card"),
        (
            "ForgetOnMoved$ Exile",
            "ForgetOnMoved$ Exile | Optional$ True",
        ),
    ] {
        assert!(
            !forge_test_blockers(&KEEPER.replace(a, b)).is_empty(),
            "{a}"
        );
    }
    let unpaired = KEEPER
        .lines()
        .filter(|l| !l.starts_with("S:"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!forge_test_blockers(&unpaired).is_empty());
}

const TRADE: &str = "Name:Test Index\nManaCost:0\nTypes:Sorcery\nK:Bargain\n\
A:SP$ ChangeZone | ChangeNum$ 1 | ChangeType$ Card | Mandatory$ True | SubAbility$ Attempt | Origin$ Library | Destination$ Exile | ExileFaceDown$ True | RememberChanged$ True | SpellDescription$ Text.\n\
SVar:Attempt:DB$ Play | Defined$ Remembered | ValidSA$ Spell.cmcLE4 | Condition$ Bargain | ImprintPlayed$ True | Controller$ You | WithoutManaCost$ True | Optional$ True | Amount$ All | SubAbility$ Fallback\n\
SVar:Fallback:DB$ ChangeZone | Origin$ Exile | Destination$ Hand | Defined$ Remembered | Hidden$ True | ConditionDefined$ Imprinted | ConditionPresent$ Card | ConditionCompare$ EQ0 | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\nOracle:Text.";

#[test]
fn cr_305_2_exiled_lands_still_use_a_normal_land_play() {
    let mut sc = game(FIND);
    sc.turn(B, Step::PrecombatMain);
    let land = sc.card(A, Library, "Island");
    sc.card(B, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.pass().pass().cast(SEARCH).pass_all();
    pick(&mut s, land);
    let exile = grant(&s, "Island", B);
    assert_eq!(s.who(), B);
    assert!(s.has(|s, o| matches!(o,OptionDesc::PlayLand{card} if s.name(*card)=="Forest")));
    s.pick("play the other land", |_, o| {
        *o == OptionDesc::PlayLand { card: exile }
    });
    let played = s.find(A, Battlefield, "Island").unwrap();
    assert_eq!(s.st.object(played).controller, B);
    assert!(s.st.object(played).special_exile.is_none());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
}

#[test]
fn cr_400_7j_the_original_spell_cannot_follow_a_different_effects_move() {
    let mut sc = game(TRADE);
    let id = sc.card(A, Library, "Test Coal");
    let mut s = Script::new(sc.build());
    s.cast(SEARCH).pass_all();
    assert_eq!(s.who(), B);
    pick(&mut s, id);
    let exile = grant(&s, "Test Coal", B);
    assert!(s.st.object(exile).face_down.is_none());
    assert!(s.find(A, Hand, "Test Coal").is_none());
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
}

#[test]
fn cr_701_24b_exile_precedes_the_shuffle_and_the_remaining_instruction_still_applies() {
    let spell = FIND
        .replace(
            "Destination$ Hand",
            "Destination$ Library | LibraryPosition$ 0 | SubAbility$ Lose",
        )
        .replace(
            "Oracle:Search",
            "SVar:Lose:DB$ LoseLife | LifeAmount$ 2\nOracle:Search",
        );
    let mut sc = game(&spell);
    let id = sc.card(A, Library, "Test Coal");
    let mut s = Script::new(sc.build());
    s.cast(SEARCH).pass_all();
    pick(&mut s, id);
    grant(&s, "Test Coal", B);
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert_eq!(s.st.zones.libraries[A.index()].len(), 6);
}

#[test]
fn cr_724_4_only_the_controller_sees_the_entire_hand_regardless_of_the_search_filter() {
    let run = |name| {
        let mut sc = game(TWO);
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        s.cast(SEARCH).pass_all();
        (
            player_view(&s.st, B),
            player_view(&s.st, C),
            seat_view(&s.st, Seat::Spectator),
        )
    };
    let (b, c, watching) = run("Test Coal");
    let (other_b, other_c, other_watching) = run("Test Night Wolf");
    assert_ne!(b, other_b);
    assert_eq!(c, other_c);
    assert_eq!(watching, other_watching);
    assert_eq!(
        b.players[A.index()].hand.as_ref().unwrap()[0].name,
        "Test Coal"
    );
}

// D-490. The player searching and the person answering can be different.
const SCREEN: &str = "Name:Test Fogbank Owl\nManaCost:W\nTypes:Creature Bird\nPT:1/1\n\
S:Mode$ Continuous | Affected$ Player.Opponent | AddKeyword$ LimitSearchLibrary | Description$ Text.\nOracle:Text.";
const DISTINCT: &str = "Name:Test Index\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Creature | ChangeNum$ 2 | Reveal$ True | DifferentNames$ True | SpellDescription$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Bell Tree\nManaCost:G\nTypes:Creature Treefolk\nPT:2/3\n\
 T:Mode$ SearchedLibrary | SearchOwnLibrary$ True | ValidPlayer$ Player.Opponent | TriggerZones$ Battlefield | Execute$ Ring | TriggerDescription$ Text.\n\
 SVar:Ring:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
fn screened(spell: &str, controller: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[spell, KEEPER, FOX, WOLF, SCREEN, BELL], &[]),
        490,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, SEARCH);
    sc.card(controller, Battlefield, "Test Fogbank Owl");
    sc
}
#[test]
fn cr_701_23f_take_four_before_filtering_and_keep_them_through_a_second_pick() {
    let mut sc = screened(DISTINCT, C);
    let watch = sc.card(C, Battlefield, "Test Bell Tree");
    sc.card(B, Battlefield, "Test Fogbank Owl");
    let fifth = sc.card(A, Library, "Test Night Wolf");
    let fox = sc.card(A, Library, "Test Day Fox");
    sc.library(A, "Forest", 3);
    let mut s = Script::new(sc.build());
    s.cast(SEARCH).pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
    let view = player_view(&s.st, A);
    assert_eq!(view.revealed.len(), 4);
    assert!(view.revealed.iter().all(|v| v.id != fifth));
    pick(&mut s, fox);
    reload(&mut s);
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert!(s.options().is_empty());
    assert_eq!(player_view(&s.st, A).revealed.len(), 4);
    assert!(player_view(&s.st, C).revealed.is_empty());
    s.respond(Response::Pick(vec![]));
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
        1
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..} if *source==watch)),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert_eq!(s.st.zones.list(Library, A).len(), 4);
    assert!(s.find(A, Hand, "Test Day Fox").is_some());
    assert!(s.find(A, Library, "Test Night Wolf").is_some());
}
#[test]
fn cr_724_4_only_the_searcher_and_controller_see_the_four_cards() {
    let mut sc = screened(FIND, B);
    sc.card(B, Battlefield, SPY);
    let hidden = sc.card(A, Library, "Test Night Wolf");
    let held = sc.card(A, Hand, "Test Night Wolf");
    sc.library(A, "Forest", 3);
    let hit = sc.card(A, Library, "Test Day Fox");
    let mut s = Script::new(sc.build());
    s.cast(SEARCH).pass_all();
    reload(&mut s);
    assert_eq!(s.who(), B);
    assert_eq!(s.options().len(), 4);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ] {
        let view = seat_view(&s.st, seat);
        knowledge::Model::new(&s.st, seat).check_view(&s.st, &view);
        assert_eq!(view.decision.is_some(), seat == Seat::Player(B));
        let seen = |id| view.revealed.iter().any(|o| o.id == id);
        assert!(!seen(hidden));
        assert_eq!(seen(held), seat == Seat::Player(B));
        assert_eq!(seen(hit), matches!(seat, Seat::Player(A | B)));
        assert_eq!(
            view.revealed.len(),
            match seat {
                Seat::Player(A) => 4,
                Seat::Player(B) => 5,
                _ => 0,
            }
        );
    }
    pick(&mut s, hit);
    grant(&s, "Test Day Fox", B);
    assert!(player_view(&s.st, B).revealed.is_empty());
}
#[test]
fn cr_701_23f_it_matters_who_is_searching_even_in_another_library() {
    for (controller, n) in [(A, 5), (C, 4)] {
        let mut sc = screened(OTHER, controller);
        sc.card(C, Library, "Test Night Wolf");
        sc.library(C, "Forest", 4);
        let mut s = Script::new(sc.build());
        s.cast(SEARCH).target_player(C).pass_all();
        assert_eq!(player_view(&s.st, A).revealed.len(), n);
        assert!(player_view(&s.st, C).revealed.is_empty());
        assert_eq!(s.options().len(), n - 4);
        s.respond(Response::Pick(vec![]));
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::SearchedLibraryOf {
                    player: A,
                    owner: C
                }
            )),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: C })), 1);
    }
}
#[test]
fn cr_701_23f_a_short_library_and_a_second_zone_keep_their_own_bounds() {
    for n in 0..=6 {
        let mut sc = screened(ZONES, C);
        let hit = sc.card(A, Graveyard, "Test Day Fox");
        sc.library(A, "Forest", n);
        let mut s = Script::new(sc.build());
        s.cast(SEARCH).pass_all();
        assert!(player_view(&s.st, A).revealed.is_empty());
        s.respond(Response::Pick(vec![0, 1]));
        assert_eq!(s.options(), [OptionDesc::Card { card: hit }]);
        assert_eq!(player_view(&s.st, A).revealed.len(), n.min(4));
        pick(&mut s, hit);
        assert!(s.find(A, Hand, "Test Day Fox").is_some());
    }
}
#[test]
fn only_a_static_opponent_limit_is_supported() {
    for bad in [
        SCREEN.replace("Player.Opponent", "You"),
        SCREEN.replace("LimitSearchLibrary", "LimitSearchLibrary:7"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1100. The spell's controller searches and controls the result.
// The player whose library is being searched owns it and shuffles.
const RECRUIT: &str = "Name:Test Index\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Battlefield | ValidTgts$ Opponent | ChangeType$ Creature | ChangeNum$ 1 | GainControl$ True | SpellDescription$ Text.\nOracle:Find a creature and put it onto the battlefield under your control.";

#[test]
fn the_searcher_controls_the_entry_and_a_later_return_uses_the_owner() {
    let mut sc = game(RECRUIT);
    sc.card(A, Hand, "Test Evict");
    let wolf = sc.card(C, Library, "Test Night Wolf");
    let mut s = Script::new(sc.build());
    let text =
        card_model::describe::rules_text(s.st.card_def(s.find(A, Hand, SEARCH).unwrap())).join(" ");
    assert!(
        text.contains("target opponent's library for a creature card")
            && text.contains("onto the battlefield under your control. Then that player shuffles"),
        "{text}"
    );
    s.cast(SEARCH);
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::Target {
            target: engine_core::stack::Target::Player(A)
        }
    )));
    s.target_player(C).pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(s.options(), [OptionDesc::Card { card: wolf }]);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(player_view(&s.st, A).revealed.len(), 7);
    for p in [B, C] {
        assert!(player_view(&s.st, p).revealed.is_empty());
    }
    reload(&mut s);
    pick(&mut s, wolf);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::SearchedLibraryOf {
                player: A,
                owner: C
            }
        )),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: C })), 1);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Revealed { .. } | Event::Shuffled { player: A | B }
        )),
        0
    );
    let entered = s.find(C, Battlefield, "Test Night Wolf").unwrap();
    assert_eq!(engine_core::layers::controller_of(&s.st, entered), A);
    assert!(player_view(&s.st, A).revealed.is_empty());
    s.cast("Test Evict").target_object(entered).pass_all();
    assert!(s.find(C, Hand, "Test Night Wolf").is_some());
}

#[test]
fn a_deliberate_miss_or_a_search_limit_still_shuffles_the_whole_target_library() {
    for controller in [A, C] {
        let mut sc = screened(RECRUIT, controller);
        sc.card(C, Library, "Test Night Wolf");
        sc.library(C, "Forest", 4);
        let mut s = Script::new(sc.build());
        s.cast(SEARCH).target_player(C).pass_all();
        assert_eq!(s.options().len(), usize::from(controller == A));
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: C })), 1);
        assert_eq!(s.st.zones.list(Library, C).len(), 5);
        assert!(s.find(C, Library, "Test Night Wolf").is_some());
    }
}

#[test]
fn a_foreign_entry_requires_a_permanent_filter_and_a_supported_searcher() {
    for bad in [
        RECRUIT.replace("GainControl$ True", "GainControl$ False"),
        RECRUIT.replace("GainControl$ True", "GainControl$ True | Chooser$ Targeted"),
        RECRUIT.replace("ChangeType$ Creature", "ChangeType$ Instant"),
        RECRUIT.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        RECRUIT.replace("GainControl$ True", "GainControl$ True | Mandatory$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2557. See docs/rules-notes/d2557-library-group-casts.md.
const READER: &str = "Test Index Reader";
const READ_ALL:&str="Name:Test Index Reader
ManaCost:0
Types:Planeswalker Toy
Loyalty:5
A:AB$ ChangeZone | Cost$ SubCounter<5/LOYALTY> | Planeswalker$ True | Ultimate$ True | Origin$ Library | Destination$ Exile | DefinedPlayer$ Player | Chooser$ You | ChangeType$ Card.nonLand | ChangeNum$ 1 | Imprint$ True | Shuffle$ True | SubAbility$ Offer
SVar:Offer:DB$ Play | Defined$ Imprinted | Amount$ All | Controller$ You | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearImprinted$ True";
const LOCAL_BAN:&str="Name:Test Reading Room
ManaCost:0
Types:Artifact
S:Mode$ Continuous | Affected$ Opponent | AddKeyword$ Spells and abilities you control can't cause you to search your library. | Description$ Text.
Oracle:Text.";
const NO_SEARCH: &str = "Name:Test Locked Shelf
ManaCost:0
Types:Artifact
S:Mode$ Continuous | Affected$ Opponent | AddKeyword$ CantSearchLibrary | Description$ Text.
Oracle:Text.";

fn reader_game() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                READ_ALL, LOCAL_BAN, NO_SEARCH, SCREEN, KEEPER, FOX, WOLF, REWARD, STRICT, RETURN,
                REBUT, TWIN, PRIZE,
            ],
            &[],
        ),
        2557,
    );
    sc.turn(A, Step::PrecombatMain);
    let reader = sc.card(A, Battlefield, READER);
    sc.counters(reader, card_model::CounterKind::LOYALTY, 5);
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc
}

fn start_reader(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.activate(READER).pay().pass_all();
    assert!(s.find(A, Graveyard, READER).is_some());
    s
}

fn assert_searching(s: &Script, open: &[PlayerId], limit: usize) {
    let owner = open[0];
    assert_eq!(s.who(), A);
    assert_eq!(
        s.kind(),
        if owner == A {
            ChoiceKind::SearchLibrary
        } else {
            ChoiceKind::ChooseFrom {
                owner,
                zone: Library,
            }
        }
    );
    let allowed: std::collections::BTreeSet<_> = open
        .iter()
        .flat_map(|&p| {
            s.st.zones.libraries[p.index()]
                .iter()
                .rev()
                .take(limit)
                .copied()
        })
        .collect();
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ] {
        let v = seat_view(&s.st, seat);
        knowledge::Model::new(&s.st, seat).check_view(&s.st, &v);
        if seat == Seat::Player(A) {
            assert_eq!(
                v.revealed
                    .iter()
                    .map(|o| o.id)
                    .collect::<std::collections::BTreeSet<_>>(),
                allowed
            );
            assert!(v.decision.is_some());
        } else {
            assert!(v.revealed.is_empty() && v.decision.is_none());
        }
    }
    assert!(s.options().iter().all(|o|matches!(o,OptionDesc::Card{card}if s.st.object(*card).owner==owner && allowed.contains(card))));
}
fn assert_free(s: &Script) {
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }),
        "{:?}",
        s.kind()
    );
    assert_eq!(s.who(), A);
}
fn all_shuffled(s: &Script) {
    for p in [A, B, C] {
        assert_eq!(
            s.count(|e| matches!(e,Event::Shuffled{player} if *player==p)),
            1
        );
    }
}

#[test]
fn compare_libraries_before_finding_then_exile_together_and_cast_in_either_order() {
    let mut sc = reader_game();
    let own = sc.card(A, Library, "Test Day Fox");
    let enemy = sc.card(B, Library, "Test Night Wolf");
    let miss = sc.card(C, Library, "Test Coal");
    let mut s = start_reader(sc);
    assert_searching(&s, &[A, B, C], usize::MAX);
    assert_eq!(s.options(), [OptionDesc::Card { card: own }]);
    pick(&mut s, own);
    assert_searching(&s, &[B, C], usize::MAX);
    reload(&mut s);
    pick(&mut s, enemy);
    assert_searching(&s, &[C], usize::MAX);
    assert_eq!(s.options(), [OptionDesc::Card { card: miss }]);
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchFound { .. } | Event::Shuffled { .. })),
        0
    );
    s.respond(Response::Pick(vec![]));
    all_shuffled(&s);
    assert_free(&s);
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.st.zones.libraries[C.index()].contains(&miss));
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchFound { player: A, .. })),
        3
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibraryOf { player: A, .. })),
        2
    );
    let fox = s.find(A, Exile, "Test Day Fox").unwrap();
    let wolf = s.find(B, Exile, "Test Night Wolf").unwrap();
    for [first, second] in [[wolf, fox], [fox, wolf]] {
        let mut game = Script::new(load_json(&save_json(&s.st)).unwrap());
        let names = [game.name(first), game.name(second)];
        pick(&mut game, first);
        game.pay();
        assert_free(&game);
        reload(&mut game);
        pick(&mut game, second);
        game.pay();
        assert_eq!(game.kind(), ChoiceKind::Priority);
        assert!(game.st.stack.iter().all(|o| o.controller == A));
        let stack: Vec<_> = game.st.stack.iter().map(|o| game.name(o.id)).collect();
        assert_eq!(stack, names);
        game.pass_all().pass_all();
        let id = game.find(B, Battlefield, "Test Night Wolf").unwrap();
        assert_eq!(engine_core::layers::chars(&game.st, id).controller, A);
        assert!(game.find(A, Battlefield, "Test Day Fox").is_some());
        game.st.check_invariants().unwrap();
    }
}
#[test]
fn apply_a_search_limit_to_each_library_before_matching_and_keep_the_empty_pick() {
    let mut sc = reader_game();
    sc.card(B, Battlefield, "Test Fogbank Owl");
    for p in [A, B, C] {
        sc.card(p, Library, "Test Day Fox");
        sc.library(p, "Island", 4);
    }
    let wolf = sc.card(C, Library, "Test Night Wolf");
    let mut s = start_reader(sc);
    for group in [&[A, B, C][..], &[B, C]] {
        assert_searching(&s, group, 4);
        assert!(s.options().is_empty());
        s.respond(Response::Pick(vec![]));
    }
    assert_searching(&s, &[C], 4);
    assert_eq!(s.options(), [OptionDesc::Card { card: wolf }]);
    pick(&mut s, wolf);
    assert_free(&s);
    s.respond(Response::Pick(vec![]));
    all_shuffled(&s);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(C, Exile, "Test Night Wolf").is_some());
    assert!(!s.can_cast("Test Night Wolf"));
}

#[test]
fn a_barred_search_is_not_a_miss_and_never_exposes_the_prohibited_library() {
    for all in [true, false] {
        let mut sc = reader_game();
        sc.card(
            B,
            Battlefield,
            if all {
                "Test Locked Shelf"
            } else {
                "Test Reading Room"
            },
        );
        for p in [A, B, C] {
            sc.card(p, Library, "Test Day Fox");
        }
        let mut s = start_reader(sc);
        if !all {
            assert_searching(&s, &[B, C], usize::MAX);
            s.respond(Response::Pick(vec![]));
            assert_searching(&s, &[C], usize::MAX);
            s.respond(Response::Pick(vec![]));
        }
        all_shuffled(&s);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 0);
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchFound { .. })),
            if all { 0 } else { 2 }
        );
        assert!(s.st.zones.exile.is_empty());
    }
}

#[test]
fn a_separate_controlled_search_does_not_grant_a_free_cast_or_access_to_other_libraries() {
    let mut sc = reader_game();
    sc.card(B, Battlefield, SPY);
    let fox = sc.card(A, Library, "Test Day Fox");
    let wolf = sc.card(C, Library, "Test Night Wolf");
    let mut s = start_reader(sc);
    assert_eq!(
        (s.who(), s.kind()),
        (B, ChoiceKind::ControlledSearch { owner: A })
    );
    for p in [A, B, C] {
        let v = player_view(&s.st, p);
        assert!(!v.revealed.iter().any(|o| o.id == wolf));
    }
    pick(&mut s, fox);
    assert_searching(&s, &[B, C], usize::MAX);
    s.respond(Response::Pick(vec![]));
    pick(&mut s, wolf);
    let locked = grant(&s, "Test Day Fox", B);
    let free = s.find(C, Exile, "Test Night Wolf").unwrap();
    assert_free(&s);
    assert_eq!(s.options(), [OptionDesc::Card { card: free }]);
    assert_ne!(free, locked);
    all_shuffled(&s);
}
#[test]
fn do_not_expand_the_search_or_the_play_permission() {
    for (a, b) in [
        ("Chooser$ You", "Chooser$ Opponent"),
        ("Card.nonLand", "Card"),
        ("ChangeNum$ 1", "ChangeNum$ 2"),
        ("Shuffle$ True", "Shuffle$ False"),
        ("Amount$ All", "Amount$ 1"),
        ("Optional$ True", "Optional$ False"),
        ("Controller$ You", "Controller$ Opponent"),
        ("WithoutManaCost$ True", "WithoutManaCost$ False"),
        ("ValidSA$ Spell", "ValidSA$ Spell | CopyCard$ True"),
        ("ClearImprinted$ True", "ClearImprinted$ False"),
    ] {
        assert!(
            !forge_test_blockers(&READ_ALL.replace(a, b)).is_empty(),
            "{b}"
        );
    }
}

#[test]
fn controlling_the_turn_does_not_lift_the_searchers_four_card_limit() {
    let mut sc = reader_game();
    sc.card(B, Battlefield, "Test Fogbank Owl");
    sc.st.turn.controller = Some(B);
    let hidden: Vec<_> = [A, B, C]
        .into_iter()
        .map(|p| {
            let secret = sc.card(p, Library, "Test Night Wolf");
            sc.library(p, "Island", 4);
            secret
        })
        .collect();
    let mut s = start_reader(sc);
    for open in (1..=3).rev() {
        assert_eq!(s.who(), B);
        assert_eq!(s.st.turn.deciding_for, Some(A));
        assert!(s.options().is_empty());
        for p in [A, B] {
            let view = player_view(&s.st, p);
            assert!(
                !view.revealed.iter().any(|o| hidden.contains(&o.id)),
                "{p:?} sees a card below the search limit"
            );
            assert_eq!(view.revealed.len(), 4 * open);
        }
        assert!(player_view(&s.st, C).revealed.is_empty());
        assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
        s.respond(Response::Pick(vec![]));
    }
    all_shuffled(&s);
}

#[test]
fn controlling_one_searchers_turn_cannot_widen_or_narrow_their_own_search() {
    for owl in [A, B] {
        let mut sc = screened(TWO, owl);
        sc.st.turn.controller = Some(B);
        let wolf = sc.card(A, Library, "Test Night Wolf");
        sc.library(A, "Island", 4);
        let mut s = Script::new(sc.build());
        s.cast(SEARCH).pass_all();
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::SearchLibrary));
        assert_eq!(s.st.turn.deciding_for, Some(A));
        let can_see = owl == A;
        assert_eq!(s.options().len(), usize::from(can_see));
        reload(&mut s);
        for (seat, limit) in [
            (A, if can_see { 5 } else { 4 }),
            (B, if can_see { 5 } else { 4 }),
            (C, 0),
        ] {
            let v = player_view(&s.st, seat);
            assert_eq!(v.revealed.len(), limit);
            assert_eq!(
                v.revealed.iter().any(|o| o.id == wolf),
                seat != C && can_see
            );
        }
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}

const REBUT: &str = "Name:Test Index Rebuttal\nManaCost:U U\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const TWIN: &str = "Name:Test Index Mouse\nManaCost:2\nTypes:Creature Mouse\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Index Spark\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 7 | SpellDescription$ Text.\nOracle:Text.";
const PRIZE: &str = "Name:Test Index Prize\nManaCost:X W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";

#[test]
fn an_initially_uncastable_counter_can_target_the_first_free_spell() {
    let mut sc = reader_game();
    let answer = sc.card(A, Library, "Test Index Rebuttal");
    let fox = sc.card(B, Library, "Test Day Fox");
    let bounce = sc.card(C, Library, "Test Evict");
    let mut s = start_reader(sc);
    for id in [answer, fox, bounce] {
        pick(&mut s, id);
    }
    let creature = s.find(B, Exile, "Test Day Fox").unwrap();
    let counter = s.find(A, Exile, "Test Index Rebuttal").unwrap();
    assert_eq!(s.options(), [OptionDesc::Card { card: creature }]);
    pick(&mut s, creature);
    s.pay();
    assert_eq!(s.options(), [OptionDesc::Card { card: counter }]);
    pick(&mut s, counter);
    s.target("Test Day Fox").pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(C, Exile, "Test Evict").is_some());
    s.pass_all();
    assert!(s.find(B, Graveyard, "Test Day Fox").is_some());
    assert!(s.find(A, Graveyard, "Test Index Rebuttal").is_some());
}

#[test]
fn legal_back_face_and_zero_x_use_the_shared_free_cast_path() {
    let mut sc = reader_game();
    let prize = sc.card(A, Library, "Test Index Prize");
    let mouse = sc.card(B, Library, "Test Index Mouse");
    let mut s = start_reader(sc);
    pick(&mut s, prize);
    pick(&mut s, mouse);
    s.respond(Response::Pick(vec![]));
    let modal = s.find(B, Exile, "Test Index Mouse").unwrap();
    s.pick("spell on the back", |_, o| {
        *o == OptionDesc::CastFace {
            card: modal,
            face: 1,
        }
    })
    .pay();
    assert_free(&s);
    let x = s.find(A, Exile, "Test Index Prize").unwrap();
    pick(&mut s, x);
    s.pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.last().unwrap().x, 0);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 47);
    assert!(s.find(B, Graveyard, "Test Index Mouse").is_some());
}

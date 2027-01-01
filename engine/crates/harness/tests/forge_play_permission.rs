//! Playing cards by an effect's permission (D-103): "exile the top card of your library;
//! until end of turn you may play it", and casting as an effect resolves. Invented cards in
//! Forge's format. Rules text: docs/rules-notes/d103-play-permission.md (CR 601.3, 601.3e,
//! 608.2g, 118.9, 107.3b, 305.1–305.3, 400.7, 611.2, 116.2a, 117.1a).

use engine_core::client::{EventView, Seat};
use engine_core::events::{Event, Until};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::{LibraryPosition, Zone};
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

/// "Exile the top `n` cards of your library. Until `until`, you may play those cards."
fn impulse(name: &str, n: u32, duration: &str, oracle: &str) -> String {
    card(
        name,
        "R",
        "Sorcery",
        &format!(
            "A:SP$ Dig | Defined$ You | DigNum$ {n} | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ DBEffect | SpellDescription$ Text.\n\
             SVar:DBEffect:DB$ Effect | StaticAbilities$ STPlay | RememberObjects$ Remembered | ForgetOnMoved$ Exile{duration} | SubAbility$ DBCleanup\n\
             SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\n\
             SVar:STPlay:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text."
        ),
        oracle,
    )
}

fn sorcery() -> String {
    card(
        "Test Spark Study",
        "R",
        "Sorcery",
        "A:SP$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.",
        "Draw a card.",
    )
}

fn instant() -> String {
    card(
        "Test Quick Study",
        "R",
        "Instant",
        "A:SP$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.",
        "Draw a card.",
    )
}

/// A scenario: P0's library ends (top last) with `top`.
fn scenario(cards: &[&str], top: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 61);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    for name in top {
        sc.card(P0, Zone::Library, name);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn in_exile(s: &Script, name: &str) -> ObjectId {
    s.find(P0, Zone::Exile, name)
        .unwrap_or_else(|| panic!("{name} in exile"))
}

fn can_cast(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::CastSpell { card } if *card == id))
}

fn can_play_land(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::PlayLand { card } if *card == id))
}

/// Pass priority, and answer anything else with the least it allows, until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("drive_until did not converge");
}

fn main_phase_of(s: &mut Script, p: PlayerId) {
    drive_until(s, |s| {
        s.st.turn.active == p
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
            && s.st.stack.is_empty()
    });
}

// CR 601.3 (2026-11-06): "A player can begin to cast a spell only if a rule or effect allows
// that player to cast it"; CR 611.2a: the effect lasts as long as it says ("until end of
// turn"); CR 116.2a / 305.2a: a land played this way is the turn's land play. CR 117.1a: a
// sorcery is still cast only in a main phase with the stack empty.
#[test]
fn cr_601_3_until_end_of_turn_you_may_play_those_cards() {
    let study = impulse(
        "Test Look Ahead",
        2,
        "",
        "Exile the top two cards of your library. Until end of turn, you may play those cards.",
    );
    let mut sc = scenario(&[&study, &sorcery()], &["Test Spark Study", "Mountain"]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Look Ahead");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Look Ahead").pay().pass_all();
    let land = in_exile(&s, "Mountain");
    let spell = in_exile(&s, "Test Spark Study");
    assert!(can_play_land(&s, land), "the land play");
    assert!(can_cast(&s, spell), "the sorcery");
    // The opponent is told which cards (they are face up in exile) and for how long.
    let mut view = EventView::new(&st0, Seat::Player(P1));
    assert!(view.redact(&s.events).iter().any(|e| matches!(
        e,
        Event::MayPlay { player, cards, until: Until::EndOfTurn, .. }
            if *player == P0 && cards.contains(&land) && cards.contains(&spell)
    )));
    let theirs = player_view(&s.st, P1);
    assert!(
        theirs
            .lasting
            .iter()
            .any(|l| l.objects.contains(&land) && l.objects.contains(&spell))
    );
    // Playing the land uses the land play.
    s.pick("play the Mountain", |_, o| {
        *o == OptionDesc::PlayLand { card: land }
    });
    assert!(s.find(P0, Zone::Battlefield, "Mountain").is_some());
    s.cast("Test Spark Study").pay();
    assert!(
        s.st.stack
            .iter()
            .any(|o| s.name(o.id) == "Test Spark Study"),
        "cast from exile"
    );
    // A third card: a land after the land play is not offered; the end of turn ends it.
    let mut sc = scenario(&[&study, &sorcery()], &["Mountain", "Test Spark Study"]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    sc.card(P0, Zone::Hand, "Test Look Ahead");
    sc.card(P0, Zone::Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.pick(
        "play the Forest",
        |s, o| matches!(o, OptionDesc::PlayLand { card } if s.name(*card) == "Forest"),
    );
    s.cast("Test Look Ahead").pay().pass_all();
    let land = in_exile(&s, "Mountain");
    let spell = in_exile(&s, "Test Spark Study");
    assert!(!can_play_land(&s, land), "CR 305.2b: no land play left");
    // The next turn (the opponent's), and P0's after that: gone.
    main_phase_of(&mut s, P1);
    main_phase_of(&mut s, P0);
    assert!(!can_play_land(&s, land) && !can_cast(&s, spell));
    assert!(s.st.lasting.is_empty(), "ended at cleanup");
}

// CR 611.2a: "until the end of your next turn" — through the opponent's turn and P0's next,
// gone after. CR 305.3 / 116.2a: no land is played on another player's turn; CR 117.1a: an
// instant may be cast then, a sorcery not.
#[test]
fn cr_611_2a_until_the_end_of_your_next_turn() {
    let stage = impulse(
        "Test Stage Light",
        3,
        " | Duration$ UntilTheEndOfYourNextTurn",
        "Exile the top three cards of your library. Until the end of your next turn, you may play those cards.",
    );
    let mut sc = scenario(
        &[&stage, &sorcery(), &instant()],
        &["Test Quick Study", "Test Spark Study", "Mountain"],
    );
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Stage Light");
    let mut s = Script::new(sc.build());
    s.cast("Test Stage Light").pay().pass_all();
    let land = in_exile(&s, "Mountain");
    let sorc = in_exile(&s, "Test Spark Study");
    let inst = in_exile(&s, "Test Quick Study");
    // The opponent's turn: the instant only.
    main_phase_of(&mut s, P1);
    s.pass();
    assert_eq!(s.who(), P0, "P0 has priority in P1's turn");
    assert!(can_cast(&s, inst));
    assert!(!can_cast(&s, sorc) && !can_play_land(&s, land));
    // P0's next turn: everything.
    main_phase_of(&mut s, P0);
    assert!(can_cast(&s, inst) && can_cast(&s, sorc) && can_play_land(&s, land));
    // The turn after: nothing.
    main_phase_of(&mut s, P1);
    main_phase_of(&mut s, P0);
    assert!(!can_cast(&s, inst) && !can_cast(&s, sorc) && !can_play_land(&s, land));
}

// CR 400.7: a card that leaves exile and comes back is a new object — the permission was
// for the old one.
#[test]
fn cr_400_7_a_card_that_moved_is_not_covered() {
    let study = impulse(
        "Test Look Ahead",
        1,
        "",
        "Exile the top card of your library. Until end of turn, you may play that card.",
    );
    let mut sc = scenario(&[&study, &sorcery()], &["Test Spark Study"]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Look Ahead");
    let mut s = Script::new(sc.build());
    s.cast("Test Look Ahead").pay().pass_all();
    let spell = in_exile(&s, "Test Spark Study");
    assert!(can_cast(&s, spell));
    let mut st: GameState = s.st.clone();
    let g = engine_core::actions::move_object(
        &mut st,
        spell,
        Zone::Graveyard,
        LibraryPosition::Top,
        None,
    );
    let back =
        engine_core::actions::move_object(&mut st, g, Zone::Exile, LibraryPosition::Top, None);
    let s2 = Script::new(st);
    assert!(!can_cast(&s2, back), "a new object");
}

// "Exile the top card of target opponent's library. Until end of turn, you may cast that
// card": a card another player owns is cast by this one (its controller, CR 601.2a), only
// as a spell ("cast": not a land, CR 305.9 is about land cards).
#[test]
fn cr_601_3_casting_an_opponents_exiled_card() {
    let raid = card(
        "Test Raid",
        "R",
        "Sorcery",
        "A:SP$ Dig | ValidTgts$ Opponent | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ DBEffect | SpellDescription$ Text.\n\
         SVar:DBEffect:DB$ Effect | StaticAbilities$ STPlay | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\n\
         SVar:STPlay:Mode$ Continuous | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile | MayPlay$ True | Description$ Text.",
        "Exile the top card of target opponent's library. Until end of turn, you may cast that card.",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&raid, &sorcery()], &[]),
        61,
    );
    sc.library(P0, "Forest", 20);
    sc.library(P1, "Forest", 20);
    sc.card(P1, Zone::Library, "Test Spark Study");
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Raid");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Raid").target_player(P1).pay().pass_all();
    let spell = s.find(P1, Zone::Exile, "Test Spark Study").unwrap();
    assert!(can_cast(&s, spell));
    s.pick("cast it", |_, o| {
        *o == OptionDesc::CastSpell { card: spell }
    });
    s.pay();
    let top = s.st.stack.last().unwrap();
    assert_eq!(top.controller, P0, "cast by P0");
    assert_eq!(s.st.object(top.id).owner, P1, "owned by P1");
    // A land of theirs exiled this way is not played.
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&raid], &[]),
        61,
    );
    sc.library(P0, "Forest", 20);
    sc.library(P1, "Forest", 20);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    sc.card(P0, Zone::Hand, "Test Raid");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Raid").target_player(P1).pay().pass_all();
    let forest = s.find(P1, Zone::Exile, "Forest").unwrap();
    assert!(!can_play_land(&s, forest));
}

// Invariant 15: what stays blocked, by name.
#[test]
fn what_stays_blocked() {
    // "You may spend mana as though it were mana of any color to cast it": a rider not built.
    let rider = card(
        "Test Rider Raid",
        "R",
        "Sorcery",
        "A:SP$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ DBEffect | SpellDescription$ Text.\n\
         SVar:DBEffect:DB$ Effect | StaticAbilities$ STPlay | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\n\
         SVar:STPlay:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.",
        "Exile the top card of your library. Until end of turn, you may cast that card, and you may spend mana as though it were mana of any color to cast that spell.",
    );
    let b = forge_test_blockers(&rider);
    assert!(
        b.iter().any(|x| x == "oracle:spend mana as though"),
        "{b:?}"
    );
    let ignore = impulse(
        "Test Ignore Color",
        1,
        "",
        "Exile the top card of your library. Until end of turn, you may play that card.",
    )
    .replace(
        "MayPlay$ True |",
        "MayPlay$ True | MayPlayIgnoreColor$ True |",
    );
    let b = forge_test_blockers(&ignore);
    assert!(b.iter().any(|x| x.contains("MayPlayIgnoreColor")), "{b:?}");
    let other = impulse(
        "Test Next Upkeep",
        1,
        " | Duration$ UntilYourNextUpkeep",
        "Exile the top card of your library. Until your next upkeep, you may play that card.",
    );
    let b = forge_test_blockers(&other);
    assert!(
        b.iter().any(|x| x == "Effect:duration UntilYourNextUpkeep"),
        "{b:?}"
    );
}

fn rules_text(cards: &[&str], name: &str) -> String {
    let cat = forge_test_catalog(cards, &[]);
    card_model::describe::rules_text(cat.get(cat.find(name).unwrap())).join(" / ")
}

// CR 406.3 (2026-11-06): exiled cards are face up — every player sees each as it arrives;
// "exile the top two cards" is no look (CR 701.20e is about looking). The card reads as
// printed, and the opponent's events identify the card in exile without a look before.
#[test]
fn cr_406_3_exiling_the_top_cards_is_not_a_look() {
    let study = impulse(
        "Test Look Ahead",
        2,
        " | Duration$ UntilTheEndOfYourNextTurn",
        "Exile the top two cards of your library. Until the end of your next turn, you may play those cards.",
    );
    assert_eq!(
        rules_text(&[&study], "Test Look Ahead"),
        "Exile the top two cards of your library. Until the end of your next turn, you may \
         play those cards."
    );
    let one = impulse(
        "Test Peek Ahead",
        1,
        "",
        "Exile the top card of your library. Until end of turn, you may play that card.",
    );
    assert_eq!(
        rules_text(&[&one], "Test Peek Ahead"),
        // (Both are printed: "You may play that card this turn" is the newer wording.)
        "Exile the top card of your library. You may play that card this turn."
    );
    let mut sc = scenario(&[&study, &sorcery()], &["Test Spark Study", "Mountain"]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    sc.card(P0, Zone::Hand, "Test Look Ahead");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Look Ahead").pay().pass_all();
    let spell = in_exile(&s, "Test Spark Study");
    let land = in_exile(&s, "Mountain");
    for seat in [Seat::Player(P0), Seat::Player(P1), Seat::Spectator] {
        let events = EventView::new(&st0, seat).redact(&s.events);
        assert!(
            !events.iter().any(|e| matches!(
                e,
                Event::LookedAt { .. } | Event::LookedAtLibrary { .. } | Event::Revealed { .. }
            )),
            "{seat:?}: no look, no reveal"
        );
        for id in [spell, land] {
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, Event::Identified { object, .. } if *object == id)),
                "{seat:?} sees {id:?} as it is exiled"
            );
        }
    }
}

// "Target opponent exiles the top card of their library. You may play that card this turn."
#[test]
fn target_opponent_exiles_the_top_card_of_their_library() {
    let hairpin = card(
        "Test Hairpin",
        "2 R",
        "Artifact",
        "A:AB$ Dig | Cost$ 2 T | ValidTgts$ Opponent | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ DBEffect | SpellDescription$ Text.\n\
         SVar:DBEffect:DB$ Effect | StaticAbilities$ STPlay | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\n\
         SVar:STPlay:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.",
        "{2}, {T}: Target opponent exiles the top card of their library. You may play that card this turn.",
    );
    assert_eq!(
        rules_text(&[&hairpin], "Test Hairpin"),
        "{2}, {T}: Target opponent exiles the top card of their library. You may play that \
         card this turn."
    );
}

// D-249. A single remembered card with ExileOnMoved.
// See docs/rules-notes/d249-one-card-permissions.md.
#[test]
fn one_exiled_card_is_playable_only_in_the_permitted_turn() {
    let study = impulse(
        "Test Impulse",
        1,
        "",
        "Exile the top card of your library. You may play that card this turn.",
    )
    .replace("ForgetOnMoved", "ExileOnMoved");
    for name in ["Mountain", "Test Spark Study"] {
        let mut sc = scenario(&[&study, &sorcery()], &[name]);
        sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
        sc.card(P0, Zone::Hand, "Test Impulse");
        let mut s = Script::new(sc.build());
        s.cast("Test Impulse").pay().pass_all();
        let card = in_exile(&s, name);
        assert_eq!(can_play_land(&s, card), name == "Mountain");
        assert_eq!(can_cast(&s, card), name == "Test Spark Study");
        assert!(s.events.iter().any(|e|matches!(e,Event::MayPlay{player,cards,until:Until::EndOfTurn,..} if *player==P0 && cards==&[card])));
        main_phase_of(&mut s, P1);
        main_phase_of(&mut s, P0);
        assert_eq!(s.st.object(card).zone, Zone::Exile);
        assert!(!can_play_land(&s, card));
        assert!(!can_cast(&s, card));
    }
}

fn grave_permission() -> String {
    card(
        "Test Restorer",
        "1",
        "Artifact",
        "A:AB$ Effect | Cost$ T | TgtZone$ Graveyard | ValidTgts$ Artifact.YouOwn | RememberObjects$ Targeted | StaticAbilities$ STPlay | ExileOnMoved$ Graveyard | SpellDescription$ Text.\n\
        SVar:STPlay:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.",
        "{T}: You may cast target artifact card from your graveyard this turn.",
    )
}

#[test]
fn graveyard_permission_covers_only_the_actual_target_and_never_its_land_face() {
    let permission = grave_permission();
    let modal = "Name:Test Tool\nManaCost:1\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\n\
        Name:Test Path\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
    for explicit in [false, true] {
        let ability = if explicit {
            permission.replace("Card.IsRemembered", "Card.IsRemembered+nonLand")
        } else {
            permission.clone()
        };
        let desc = rules_text(&[&ability], "Test Restorer");
        assert!(desc.contains("may cast target artifact card"), "{desc}");
        let mut sc = scenario(&[&ability, modal], &[]);
        sc.card(P0, Zone::Battlefield, "Test Restorer");
        sc.card(P0, Zone::Battlefield, "Mountain");
        let gift = sc.card(P0, Zone::Graveyard, "Test Tool");
        let other = sc.card(P0, Zone::Graveyard, "Test Tool");
        let theirs = sc.card(P1, Zone::Graveyard, "Test Tool");
        let mut s = Script::new(sc.build());
        assert!(!can_cast(&s, gift));
        s.activate("Test Restorer");
        assert!(!s.has(|_,o|matches!(o,OptionDesc::Target{target:engine_core::stack::Target::Object(id)} if *id==theirs)));
        s.target_object(gift).pass_all();
        assert!(can_cast(&s, gift));
        assert!(!can_cast(&s, other));
        assert!(!can_cast(&s, theirs));
        assert!(!s.has(|_, o| matches!(o,OptionDesc::PlayLandFace{card,..} if *card==gift)));
        assert!(
            s.events.iter().any(
                |e| matches!(e,Event::MayPlay{player,cards,..} if *player==P0 && cards==&[gift])
            )
        );
        let state = harness::load_json(&harness::save_json(&s.st)).unwrap();
        assert_eq!(s.st.state_hash(), state.state_hash());
        s.st = state;
        s.cast("Test Tool").pay().pass_all();
        assert!(s.find(P0, Zone::Battlefield, "Test Tool").is_some());
        assert!(!can_cast(&s, other));
    }
}

#[test]
fn losing_a_graveyard_target_does_not_transfer_a_permission_to_a_new_object() {
    let permission = grave_permission();
    let mut sc = scenario(&[&permission], &[]);
    sc.card(P0, Zone::Battlefield, "Test Restorer");
    sc.card(P0, Zone::Battlefield, "Mountain");
    let gift = sc.card(P0, Zone::Graveyard, "Test Restorer");
    let mut s = Script::new(sc.build());
    s.activate("Test Restorer").target_object(gift);
    let ex =
        engine_core::actions::move_object(&mut s.st, gift, Zone::Exile, LibraryPosition::Top, None);
    let again = engine_core::actions::move_object(
        &mut s.st,
        ex,
        Zone::Graveyard,
        LibraryPosition::Top,
        None,
    );
    s.pass_all();
    assert!(!can_cast(&s, again));
    assert!(!s.events.iter().any(|e| matches!(e, Event::MayPlay { .. })));
}

#[test]
fn exile_on_moved_cannot_silently_cover_a_multi_card_grant_or_wrong_zone() {
    let multi = impulse("Test Impulse", 2, "", "Text.").replace("ForgetOnMoved", "ExileOnMoved");
    for shape in [
        multi.clone(),
        multi
            .replace("DigNum$ 2", "DigNum$ 1")
            .replace("AffectedZone$ Exile", "AffectedZone$ Graveyard"),
        grave_permission().replace("ValidTgts$ Artifact", "TargetMax$ 2 | ValidTgts$ Artifact"),
        grave_permission().replace("AffectedZone$ Graveyard", "AffectedZone$ Exile"),
        grave_permission().replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&shape).is_empty(), "{shape}");
    }
}

// D-660. The redundant imprint record cannot create a second permission.
#[test]
fn a_plain_spell_can_record_the_same_exile_twice_for_one_permission() {
    let basic=impulse("Test Second Glance",2," | Duration$ UntilTheEndOfYourNextTurn",
        "Exile the top two cards of your library. Until the end of your next turn, you may play those cards.")
        .replace("RememberObjects$ Remembered","RememberObjects$ RememberedCard");
    let duplicate = basic.replace(
        "RememberChanged$ True",
        "RememberChanged$ True | Imprint$ True",
    );
    for version in [&basic, &duplicate] {
        let mut sc = scenario(&[version, &sorcery()], &["Mountain", "Test Spark Study"]);
        sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
        sc.card(P0, Zone::Hand, "Test Second Glance");
        let mut s = Script::new(sc.build());
        s.cast("Test Second Glance").pay().pass_all();
        assert_eq!(s.st.zones.exile.len(), 2);
        let land = in_exile(&s, "Mountain");
        let sorc = in_exile(&s, "Test Spark Study");
        main_phase_of(&mut s, P1);
        main_phase_of(&mut s, P0);
        assert!(can_play_land(&s, land) && can_cast(&s, sorc));
        main_phase_of(&mut s, P1);
        main_phase_of(&mut s, P0);
        assert!(!can_play_land(&s, land) && !can_cast(&s, sorc));
    }
    for bad in [
        duplicate.replace("RememberChanged$ True | ", ""),
        duplicate.replace("Imprint$ True", "Imprint$ False"),
        duplicate.replace("RememberedCard", "Imprinted"),
        duplicate.replace("Card.IsRemembered", "Card.IsImprinted"),
        duplicate.replace(
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Read",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-674. CR 118.12, 400.7, 601.3 and 702.51. The resolving choice
// narrows the permission, not the set exiled by the first instruction.
const MENTOR: &str = "Name:Test Coal Mentor\nManaCost:R\nTypes:Creature Goblin\nPT:2/1\n\
S:Mode$ Continuous | Affected$ Card.YouCtrl+nonCreature+wasCastFromExile | AffectedZone$ Stack | AddKeyword$ Convoke | Description$ Text.\n\
T:Mode$ Phase | Phase$ Main1 | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Offer | TriggerDescription$ Text.\n\
SVar:Offer:AB$ Dig | Cost$ Discard<1/Card> | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Pick\n\
SVar:Pick:DB$ ChooseCard | Amount$ 1 | Mandatory$ True | Choices$ Card.IsRemembered | ChoiceZone$ Exile | ChoiceTitle$ Pick a card | SubAbility$ Grant\n\
SVar:Grant:DB$ Effect | StaticAbilities$ Allowed | ExileOnMoved$ Exile | SubAbility$ Clear\n\
SVar:Allowed:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.ChosenCard | MayPlay$ True | Description$ Text.\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True\n\
Oracle:Noncreature spells you cast from exile have convoke.\\nAt the beginning of your first main phase, you may discard a card. If you do, exile the top two cards of your library, then choose one of them. You may play that card this turn.";

fn mentor(top: &[&str], accept: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MENTOR, &sorcery()], &[]),
        3,
    );
    sc.turn(P0, Step::Upkeep);
    sc.library(P1, "Forest", 10);
    sc.cards(P0, Zone::Library, top);
    sc.card(P0, Zone::Library, "Swamp"); // normal draw, then the discard
    let source = sc.card(P0, Zone::Battlefield, "Test Coal Mentor");
    sc.card(P0, Zone::Exile, "Plains");
    let mut s = Script::new(sc.build());
    drive_until(&mut s, |s| s.kind() == ChoiceKind::PayUnlessCost);
    s.pick("offer", |_, o| {
        *o == if accept {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
    if accept {
        if s.kind() == ChoiceKind::Discard {
            s.pick(
                "swamp",
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Swamp"),
            );
        }
        assert!(s.find(P0, Zone::Graveyard, "Swamp").is_some());
    }
    (s, source)
}

#[test]
fn pay_then_choose_exactly_one_of_the_new_exiles_and_convoke() {
    let (mut s, source) = mentor(&["Forest", "Test Spark Study", "Mountain"], true);
    let land = in_exile(&s, "Mountain");
    let spell = in_exile(&s, "Test Spark Study");
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: P0,
            zone: Zone::Exile
        }
    );
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: land },
            OptionDesc::Card { card: spell }
        ]
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    let mut saved = harness::load_json(&harness::save_json(&s.st)).unwrap();
    let before = s.events.len();
    let step = engine_core::step(&mut saved, Response::Pick(vec![1])).unwrap();
    s.respond(Response::Pick(vec![1]));
    assert_eq!(step.truth, s.events[before..]);
    assert_eq!(saved.state_hash(), s.st.state_hash());
    assert!(step.truth.iter().any(|e|matches!(e, Event::MayPlay{player, cards, until:Until::EndOfTurn,..} if *player==P0 && cards==&[spell])));
    assert!(!can_play_land(&s, land));
    assert!(!can_play_land(&s, in_exile(&s, "Plains")));
    assert!(can_cast(&s, spell));
    s.cast("Test Spark Study")
        .pick("convoke", |_, o| {
            *o == OptionDesc::TapToPay {
                source,
                mana: Some(engine_core::mana::ManaType::Red),
            }
        })
        .pass_all();
    assert!(s.st.object(source).tapped);
    assert!(s.find(P0, Zone::Hand, "Forest").is_some());
    assert_eq!(in_exile(&s, "Mountain"), land);
    let text = rules_text(&[MENTOR], "Test Coal Mentor");
    assert!(
        text.contains("choose one of those cards") && text.contains("play that card"),
        "{text}"
    );
}

#[test]
fn single_remaining_card_is_playable_and_declining_or_empty_grants_nothing() {
    let (s, _) = mentor(&["Mountain"], true);
    assert!(can_play_land(&s, in_exile(&s, "Mountain")));
    assert!(!can_play_land(&s, in_exile(&s, "Plains")));
    let (s, _) = mentor(&[], true);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(!s.events.iter().any(|e| matches!(e, Event::MayPlay { .. })));
    let (s, _) = mentor(&["Mountain", "Test Spark Study"], false);
    assert!(s.find(P0, Zone::Hand, "Swamp").is_some());
    assert!(s.find(P0, Zone::Exile, "Mountain").is_none());
    assert!(!s.events.iter().any(|e| matches!(e, Event::MayPlay { .. })));
}

#[test]
fn a_different_choice_or_permission_is_not_silently_accepted() {
    for (old, new) in [
        ("Mandatory$ True", "Mandatory$ False"),
        ("Amount$ 1", "Amount$ 2"),
        ("Choices$ Card.IsRemembered", "Choices$ Card"),
        (
            "ExileOnMoved$ Exile",
            "ExileOnMoved$ Exile | Duration$ Permanent",
        ),
        ("Card.ChosenCard", "Card.IsRemembered"),
        (
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
        ("ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        assert!(
            !forge_test_blockers(&MENTOR.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}

// D-1465. The searcher controls the trigger, the damaged player owns the library.
const RAIDER: &str = r#"Name:Test Marsh Raider
ManaCost:2
Types:Creature Merfolk
PT:2/2
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Raid | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Raid:DB$ ChangeZone | Origin$ Library | Destination$ Exile | DefinedPlayer$ TriggeredTarget | Chooser$ You | ChangeType$ Artifact | ChangeNum$ 1 | RememberChanged$ True | SubAbility$ Use
SVar:Use:DB$ Effect | StaticAbilities$ Take | ExileOnMoved$ Exile | RememberObjects$ Remembered | SubAbility$ Done
SVar:Take:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.
SVar:Done:DB$ Cleanup | ClearRemembered$ True
Oracle:Whenever this creature deals combat damage to a player, search that player's library for an artifact card and exile it. Then that player shuffles. Until end of turn, you may play that card."#;

fn raid_search() -> (Script, ObjectId, ObjectId) {
    let prize = "Name:Test Stolen Jewel\nManaCost:1\nTypes:Artifact\nOracle:";
    let land = "Name:Test Stolen Jewel Bay\nManaCost:no cost\nTypes:Artifact Land\nA:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RAIDER, prize, land], &[]),
        1465,
    );
    sc.turn(P0, Step::BeginningOfCombat);
    for p in [P0, P1] {
        sc.library(p, "Forest", 8);
    }
    let attacker = sc.card(P0, Zone::Battlefield, "Test Marsh Raider");
    sc.card(P0, Zone::Battlefield, "Island");
    let prize = sc.card(P1, Zone::Library, "Test Stolen Jewel");
    let land = sc.card(P1, Zone::Library, "Test Stolen Jewel Bay");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: P1,
        }
    });
    drive_until(&mut s, |g| {
        matches!(
            g.kind(),
            ChoiceKind::ChooseFrom {
                owner: P1,
                zone: Zone::Library
            }
        )
    });
    assert_eq!(s.who(), P0);
    assert_eq!(s.options().len(), 2);
    assert!(player_view(&s.st, P1).revealed.is_empty());
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::SearchedLibraryOf {
                player: P0,
                owner: P1
            }
        )),
        1
    );
    (s, prize, land)
}

#[test]
fn damaged_player_keeps_ownership_and_the_searcher_uses_normal_play_timing() {
    for land in [false, true] {
        let (mut s, prize, bay) = raid_search();
        let card = if land { bay } else { prize };
        let name = if land {
            "Test Stolen Jewel Bay"
        } else {
            "Test Stolen Jewel"
        };
        let mut resumed = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut resumed] {
            g.pick("exile", |_, o| *o == OptionDesc::Card { card });
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: P1 })), 1);
            let id = g.find(P1, Zone::Exile, name).unwrap();
            assert!(!can_cast(g, id) && !can_play_land(g, id));
            drive_until(g, |h| {
                h.st.turn.step == Step::PostcombatMain && h.kind() == ChoiceKind::Priority
            });
            if land {
                assert!(can_play_land(g, id));
                g.pick("play land", |_, o| *o == OptionDesc::PlayLand { card: id });
            } else {
                assert!(can_cast(g, id));
                g.cast(name).pay().pass_all();
            }
            let new = g.find(P1, Zone::Battlefield, name).unwrap();
            assert_eq!(g.st.object(new).owner, P1);
            assert_eq!(engine_core::layers::controller_of(&g.st, new), P0);
        }
        assert_eq!(s.st.state_hash(), resumed.st.state_hash());
    }
}
#[test]
fn failed_search_shuffles_and_unused_permission_expires() {
    let (mut s, _, _) = raid_search();
    s.respond(Response::Pick(vec![]));
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: P1 })), 1);
    let (mut s, prize, _) = raid_search();
    s.pick("exile", |_, o| *o == OptionDesc::Card { card: prize });
    let id = s.find(P1, Zone::Exile, "Test Stolen Jewel").unwrap();
    main_phase_of(&mut s, P1);
    main_phase_of(&mut s, P0);
    assert!(!can_cast(&s, id));
}

#[test]
fn other_chooser_and_multi_card_expiration_cannot_use_this_one_card_permission() {
    for bad in [
        RAIDER.replace("Chooser$ You", "Chooser$ Opponent"),
        RAIDER.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        RAIDER.replace("Destination$ Exile", "Destination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1479. A random card from one graveyard, not a library search.
const TRAIL: &str = "Name:Test Salt Explorer\nManaCost:1 R\nTypes:Creature Scout\nPT:2/2\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Trip | Threshold$ True | TriggerDescription$ Text.\n\
SVar:Trip:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | ChangeNum$ 1 | DefinedPlayer$ You | Hidden$ True | Mandatory$ True | AtRandom$ True | RememberChanged$ True | SubAbility$ Lease\n\
SVar:Lease:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Offer | SubAbility$ End | ExileOnMoved$ Exile\n\
SVar:Offer:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Whenever this creature attacks, if there are seven or more cards in your graveyard, exile a card at random from your graveyard. You may play that card this turn.";
fn trail(count: usize, land: bool) -> Script {
    let gift = card(
        "Test Salt Gift",
        "0",
        "Sorcery",
        "A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.",
        "Text.",
    );
    let mut sc = scenario(&[TRAIL, &gift], &[]);
    sc.turn(P0, Step::BeginningOfCombat);
    let attacker = sc.card(P0, Zone::Battlefield, "Test Salt Explorer");
    let name = if land { "Mountain" } else { "Test Salt Gift" };
    sc.card(P0, Zone::Exile, name);
    sc.card(P1, Zone::Graveyard, name);
    for _ in 0..count {
        sc.card(P0, Zone::Graveyard, name);
    }
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: P1,
        }
    });
    s
}

#[test]
fn random_exile_replays_and_allows_only_that_object_at_its_normal_time() {
    for land in [true, false] {
        let mut s = trail(7, land);
        assert_eq!(s.st.stack.len(), 1);
        let before = s.st.zones.exile[0];
        let mut loaded = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        s.pass_all();
        loaded.pass_all();
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
        assert_eq!(s.st.zones.exile.len(), 2);
        let id = s.st.zones.exile[1];
        assert_eq!(s.st.zones.list(Zone::Graveyard, P0).len(), 6);
        assert_eq!(s.st.zones.list(Zone::Graveyard, P1).len(), 1);
        assert!(!can_play_land(&s, id) && !can_cast(&s, id));
        drive_until(&mut s, |g| {
            g.st.turn.step == Step::PostcombatMain && g.kind() == ChoiceKind::Priority
        });
        assert!(!can_play_land(&s, before) && !can_cast(&s, before));
        assert_eq!((can_play_land(&s, id), can_cast(&s, id)), (land, !land));
        if land {
            s.pick("play exiled land", |_, o| {
                *o == OptionDesc::PlayLand { card: id }
            });
            assert!(s.find(P0, Zone::Battlefield, "Mountain").is_some());
        } else {
            s.cast("Test Salt Gift").pay().pass_all();
            assert_eq!(s.st.player(P0).life, 42);
        }
        assert_eq!(s.st.zones.exile, [before]);
    }
}

#[test]
fn graveyard_condition_and_expiration_are_independent_of_permission() {
    assert!(trail(6, true).st.stack.is_empty());
    let mut s = trail(8, true);
    s.pass_all();
    let id = s.st.zones.exile[1];
    main_phase_of(&mut s, P1);
    main_phase_of(&mut s, P0);
    assert!(!can_play_land(&s, id));
    assert!(!forge_test_blockers(&TRAIL.replace("ChangeNum$ 1", "ChangeNum$ 2")).is_empty());
    assert!(!forge_test_blockers(&TRAIL.replace("at random", "of your choice")).is_empty());
}

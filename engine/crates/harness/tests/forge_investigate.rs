//! D-122. Investigate (CR 701.16a), distinct from creating a Clue directly.
//! Invented Forge scripts, compiled and played. See docs/rules-notes/d122-investigate.md.

use card_model::CardType;
use engine_core::client::{EventView, HIDDEN, Seat};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, GameState, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const TOKENS: [(&str, &str); 1] = [(
    "c_a_clue_draw",
    "Name:Test Lead Token\nManaCost:no cost\nTypes:Artifact Clue\n\
     A:AB$ Draw | Cost$ 2 Sac<1/CARDNAME/this artifact> | SpellDescription$ Text.\nOracle:Text.",
)];

const START: &str = "Name:Test First Lead\nManaCost:U\nTypes:Instant\n\
    A:SP$ Investigate | SpellDescription$ Text.\nOracle:Investigate.";
const TWICE: &str = "Name:Test Two Leads\nManaCost:U\nTypes:Instant\n\
    A:SP$ Investigate | Num$ 2 | SpellDescription$ Text.\nOracle:Investigate twice.";
const DOUBLE: &str = "Name:Test Twofold\nManaCost:2\nTypes:Enchantment\n\
    R:Event$ CreateToken | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Twice | Description$ Text.\n\
    SVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &TOKENS),
        122,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn clues(s: &Script, player: PlayerId) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.name(id) == "Test Lead Token" && chars(&s.st, id).controller == player)
        .count()
}

fn investigations(s: &Script, p: PlayerId) -> usize {
    s.count(|e| matches!(e, Event::Investigated { player, .. } if *player == p))
}

// CR 701.16a, 111.10f, 602.2 (2026-11-06). A real, usable token. The draw
// uses the stack, the sacrifice is part of the cost and the drawn card is hidden.
#[test]
fn cr_701_16_clue_ability_and_public_event() {
    let mut sc = scenario(&[START]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test First Lead");
    let st = sc.build();
    let mut view = EventView::new(&st, Seat::Spectator);
    let mut s = Script::new(st);
    s.cast("Test First Lead").pay().pass_all();
    let id = s.find(P0, Zone::Battlefield, "Test Lead Token").unwrap();
    let c = chars(&s.st, id);
    assert!(s.st.object(id).is_token && c.is(CardType::Artifact));
    assert!(c.colors.is_empty() && c.subtypes == ["Clue"]);
    assert_eq!(c.controller, P0);
    s.activate("Test Lead Token").pay();
    assert_eq!(clues(&s, P0), 0);
    assert_eq!(s.st.zones.list(Zone::Hand, P0).len(), 0);
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed { player: P0, .. })),
        1
    );
    s.pass_all();
    assert_eq!(s.st.zones.list(Zone::Hand, P0).len(), 1);
    let public = view.redact(&s.events);
    assert!(public.contains(&Event::Investigated {
        player: P0,
        first_this_turn: true
    }));
    assert!(public.contains(&Event::Drew {
        player: P0,
        card: HIDDEN
    }));
    assert!(
        public.iter().any(
            |e| matches!(e, Event::TokenCreated { object, controller: P0, .. } if *object == id)
        )
    );
}

// CR 614.5, 616.1, 608.2c (2026-11-06). Choose the replacement order twice,
// each time with one creation, and serialize midway through resolving the spell.
#[test]
fn cr_616_1_replacements_per_investigation() {
    let mut sc = scenario(&[TWICE, DOUBLE]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Test Twofold", "Test Twofold"],
    );
    sc.card(P0, Zone::Hand, "Test Two Leads");
    let mut s = Script::new(sc.build());
    s.cast("Test Two Leads").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(investigations(&s, P0), 0);
    let mut loaded: GameState =
        serde_json::from_slice(&serde_json::to_vec(&s.st).unwrap()).unwrap();
    for n in 1..=2 {
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        let choice = Response::Pick(vec![0]);
        let old = s.events.len();
        s.respond(choice.clone());
        let out = engine_core::step(&mut loaded, choice).unwrap();
        assert_eq!(&s.events[old..], out.truth);
        assert_eq!(s.st.state_hash(), loaded.state_hash());
        assert_eq!(investigations(&s, P0), n);
        assert_eq!(clues(&s, P0), 4 * n);
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

// CR 608.2h (2026-11-06). Count exactly once, even when each action changes
// the answer. Zero actions create no Clues and trigger nothing.
#[test]
fn cr_608_2h_count_once() {
    let count = "Name:Test Follow Leads\nManaCost:U\nTypes:Sorcery\n\
        A:SP$ Investigate | Defined$ You | Num$ X | SpellDescription$ Text.\n\
        SVar:X:Count$Valid Artifact.YouCtrl\nOracle:Text.";
    for n in [0, 2] {
        let mut sc = scenario(&[count, TWICE]);
        sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
        sc.cards(P0, Zone::Hand, &["Test Follow Leads", "Test Two Leads"]);
        let mut s = Script::new(sc.build());
        if n > 0 {
            s.cast("Test Two Leads").pay().pass_all();
        }
        s.cast("Test Follow Leads").pay().pass_all();
        assert_eq!(clues(&s, P0), 2 * n);
        assert_eq!(investigations(&s, P0), 2 * n);
    }
}

// CR 608.2b, 608.2h (2026-11-06). The legal target is gone by the time
// the second instruction is reached. If gone before resolution the spell fizzles.
#[test]
fn cr_608_2h_controller_of_destroyed_target() {
    let spell = "Name:Test Forensics\nManaCost:U\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | SubAbility$ Lead | SpellDescription$ Text.\n\
        SVar:Lead:DB$ Investigate | Defined$ TargetedController\nOracle:Text.";
    let bear = "Name:Test Suspect\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:";
    let mut sc = scenario(&[spell, bear]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Forensics", "Test Forensics"]);
    sc.card(P1, Zone::Battlefield, "Test Suspect");
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.cast("Test Forensics").target("Test Suspect").pay();
    }
    s.pass_all().pass_all();
    assert!(s.find(P1, Zone::Graveyard, "Test Suspect").is_some());
    assert_eq!(clues(&s, P1), 1);
    assert_eq!(investigations(&s, P1), 1);
    assert_eq!(investigations(&s, P0), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}

// CR 701.16a, 603.2 (2026-11-06). A player creating a Clue directly
// does not investigate. The trigger knows which opponent investigated.
#[test]
fn cr_603_2_investigating_is_distinct_from_creating_clues() {
    let watch = "Name:Test Lead Watch\nManaCost:2\nTypes:Artifact\n\
        T:Mode$ Investigated | ValidPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
        SVar:Reward:DB$ GainLife | Defined$ TriggeredPlayer | LifeAmount$ 3\nOracle:Text.";
    let give = "Name:Test Give Lead\nManaCost:U\nTypes:Instant\n\
        A:SP$ Investigate | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Target player investigates.";
    let mut sc = scenario(&[watch, give, DOUBLE, START]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Island", "Test Lead Watch"],
    );
    sc.card(P1, Zone::Battlefield, "Test Twofold");
    sc.cards(P0, Zone::Hand, &["Test First Lead", "Test Give Lead"]);
    let mut s = Script::new(sc.build());
    s.cast("Test First Lead").pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Give Lead").target_player(P1).pay().pass_all();
    assert_eq!(clues(&s, P1), 2);
    assert_eq!(investigations(&s, P1), 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P1).life, 43);
    assert_eq!(s.st.player(P0).life, 40);
    for owner in [
        "",
        " | TokenOwner$ ThisTargetedPlayer",
        " | TokenOwner$ TargetedPlayer",
    ] {
        let direct = format!(
            "Name:Test Handout\nManaCost:U\nTypes:Instant\n\
            A:SP$ Token | TokenScript$ c_a_clue_draw | ValidTgts$ Opponent{owner} | SpellDescription$ Text.\nOracle:Text."
        );
        let mut sc = scenario(&[watch, &direct]);
        sc.cards(P0, Zone::Battlefield, &["Island", "Test Lead Watch"]);
        sc.card(P0, Zone::Hand, "Test Handout");
        let mut s = Script::new(sc.build());
        s.cast("Test Handout").target_player(P1).pay().pass_all();
        assert_eq!(clues(&s, P1), 1);
        assert!(s.st.stack.is_empty());
        assert_eq!(investigations(&s, P1), 0);
    }
}

// CR 608.2d (2026-11-06). The investigating player makes the choice.
#[test]
fn cr_608_2d_may_investigate() {
    let opt = "Name:Test Offer Lead\nManaCost:U\nTypes:Instant\n\
        A:SP$ Investigate | ValidTgts$ Opponent | Optional$ True | SpellDescription$ Text.\nOracle:Target opponent may investigate.";
    for accept in [false, true] {
        let mut sc = scenario(&[opt]);
        sc.card(P0, Zone::Battlefield, "Island");
        sc.card(P0, Zone::Hand, "Test Offer Lead");
        let mut s = Script::new(sc.build());
        let cat = &s.st.catalog;
        assert_eq!(
            card_model::describe::rules_text(cat.get(cat.find("Test Offer Lead").unwrap())),
            ["Target opponent may investigate."]
        );
        s.cast("Test Offer Lead").target_player(P1).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        assert_eq!(s.who(), P1);
        s.pick("answer", |_, o| matches!(o, OptionDesc::Accept) == accept);
        assert_eq!(investigations(&s, P1), usize::from(accept));
        assert_eq!(clues(&s, P1), usize::from(accept));
    }
}

#[test]
fn unsupported_investigation_shapes_stay_blocked() {
    for (params, why) in [
        ("", "token:c_a_clue_draw"),
        (" | Num$ BadCount", "expr:"),
        (" | ValidTgts$ Creature", "Investigate:target"),
        (" | Defined$ TargetedOpponent", "defined:player"),
        (
            " | ValidTgts$ Player | Defined$ You",
            "param:target+Defined",
        ),
        (
            " | RememberTokens$ True",
            "param:Investigate.RememberTokens",
        ),
        (
            " | RememberInvestigatingPlayers$ True",
            "param:Investigate.RememberInvestigatingPlayers",
        ),
        (" | Num$ 2 | Optional$ True", "param:Investigate.Optional"),
        (
            " | Defined$ Player | Optional$ True",
            "param:Investigate.Optional",
        ),
        (" | TokenTapped$ True", "param:Investigate.TokenTapped"),
    ] {
        let b = forge_test_blockers(&format!(
            "Name:Test Unknown Lead\nManaCost:U\nTypes:Instant\nA:SP$ Investigate{params} | SpellDescription$ Text.\nOracle:Text."
        ));
        assert!(b.iter().any(|x| x.starts_with(why)), "{params}: {b:?}");
    }
    let b = forge_test_blockers(
        "Name:Test Earliest Lead\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ Investigated | ValidPlayer$ You | FirstTime$ Maybe | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
        SVar:Reward:DB$ Draw\nOracle:Text.",
    );
    assert!(
        b.iter().any(|x| x.contains("Investigated.FirstTime")),
        "{b:?}"
    );
}

// CR 603.10a, 701.21a (2026-11-06). A sacrifice trigger sees the Clue
// as it was. Neither investigating nor the token entering triggers it.
#[test]
fn cr_603_10a_sacrificing_a_token() {
    let watcher = "Name:Test Clue Keeper\nManaCost:2\nTypes:Artifact\n\
        T:Mode$ Sacrificed | ValidPlayer$ You | ValidCard$ Permanent.token+YouCtrl | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
        SVar:Reward:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
    let mut sc = scenario(&[START, watcher]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Forest", "Forest", "Test Clue Keeper"],
    );
    sc.card(P0, Zone::Hand, "Test First Lead");
    let mut s = Script::new(sc.build());
    s.cast("Test First Lead").pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.activate("Test Lead Token").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 42);
    assert!(s.st.zones.list(Zone::Hand, P0).is_empty());
    s.pass_all();
    assert_eq!(s.st.zones.list(Zone::Hand, P0).len(), 1);
    let b = forge_test_blockers(&watcher.replace("Destination$ Battlefield", "Destination$ Exile"));
    assert!(
        b.iter().any(|x| x.contains("Sacrificed.Destination")),
        "{b:?}"
    );
}

// CR 101.4, 111.2, 121.2c (2026-11-06). A pair in a three-player game.
// The target acts first here because it is their turn.
#[test]
fn cr_121_2c_you_and_target_opponent() {
    const P2: PlayerId = PlayerId(2);
    let draw = "Name:Test Trade Notes\nManaCost:U\nTypes:Instant\n\
        A:SP$ Draw | ValidTgts$ Opponent | Defined$ TargetedAndYou | NumCards$ 2 | SpellDescription$ Text.\nOracle:You and target opponent each draw two cards.";
    let give = "Name:Test Share Notes\nManaCost:U\nTypes:Instant\n\
        A:SP$ Token | ValidTgts$ Opponent | TokenOwner$ TargetedAndYou | TokenScript$ c_a_clue_draw | TokenTapped$ True | SpellDescription$ Text.\nOracle:Text.";
    let cat = forge_test_catalog(&[draw, give], &TOKENS);
    assert_eq!(
        card_model::describe::rules_text(cat.get(cat.find("Test Trade Notes").unwrap())),
        ["You and target opponent each draw two cards."]
    );
    let mut sc = Scenario::new(GameConfig::commander(3), cat, 122);
    for p in [P0, P1, P2] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P1, Zone::Hand, &["Test Trade Notes", "Test Share Notes"]);
    sc.cards(P1, Zone::Battlefield, &["Island", "Island"]);
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Trade Notes")
        .target_player(P0)
        .pay()
        .pass_all();
    let draws: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Drew { player, .. } => Some(*player),
            _ => None,
        })
        .collect();
    assert_eq!(draws, [P0, P0, P1, P1]);
    s.pass()
        .cast("Test Share Notes")
        .target_player(P0)
        .pay()
        .pass_all();
    assert_eq!(clues(&s, P2), 0);
    for p in [P0, P1] {
        let token = s.find(p, Zone::Battlefield, "Test Lead Token").unwrap();
        assert!(s.st.object(token).tapped);
        assert_eq!(investigations(&s, p), 0);
    }
    for bad in [
        draw.replace("Opponent", "Player"),
        give.replace("Opponent", "Player"),
        give.replace("Opponent", "Creature"),
        draw.replace("Opponent", "Opponent | TargetMin$ 0"),
    ] {
        let b = forge_test_blockers(&bad);
        assert!(b.iter().any(|b| b.contains("TargetedAndYou")), "{b:?}");
    }
}

// CR 608.2b–c (2026-11-06). The player draws, that same player discards,
// and a separate target on a later link is still usable.
#[test]
fn cr_608_2c_own_and_earlier_targets() {
    let loot = "Name:Test Clear Desk\nManaCost:U\nTypes:Sorcery\n\
        A:SP$ Draw | ValidTgts$ Player | Defined$ ThisTargetedPlayer | NumCards$ 2 | SubAbility$ File | SpellDescription$ Text.\n\
        SVar:File:DB$ Discard | Defined$ ParentTarget | Mode$ TgtChoose | NumCards$ 1 | SubAbility$ End\n\
        SVar:End:DB$ Destroy | ValidTgts$ Artifact | Defined$ ThisTargetedCard\nOracle:Text.";
    let mut sc = scenario(&[START, loot]);
    sc.cards(P0, Zone::Hand, &["Test First Lead", "Test Clear Desk"]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    let mut s = Script::new(sc.build());
    s.cast("Test First Lead").pay().pass_all();
    s.cast("Test Clear Desk")
        .target_player(P1)
        .target("Test Lead Token")
        .pay()
        .pass_all();
    assert_eq!(s.who(), P1);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert_eq!(s.st.zones.list(Zone::Hand, P1).len(), 2);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.zones.list(Zone::Hand, P1).len(), 1);
    assert_eq!(clues(&s, P0), 0);
    for bad in [
        loot.replace("ThisTargetedPlayer", "ParentTarget"),
        loot.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        loot.replace("ValidTgts$ Artifact", "ValidTgts$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

// CR 701.23 (2026-11-06). The earlier target owns the searched library
// and chooses the card. The resolving spell has no additional target.
#[test]
fn cr_701_23_parent_player_searches() {
    let spell = "Name:Test Map Room\nManaCost:G\nTypes:Instant\n\
        A:SP$ GainLife | ValidTgts$ Opponent | LifeAmount$ 3 | SubAbility$ Find | SpellDescription$ Text.\n\
        SVar:Find:DB$ ChangeZone | DefinedPlayer$ ParentTarget | Origin$ Library | Destination$ Battlefield | Tapped$ True | ChangeType$ Land.Basic\nOracle:Text.";
    let mut sc = scenario(&[spell]);
    sc.card(P0, Zone::Hand, "Test Map Room");
    sc.card(P0, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Map Room").target_player(P1).pay().pass_all();
    assert_eq!(s.who(), P1);
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    s.respond(Response::Pick(vec![0]));
    let id = s.find(P1, Zone::Battlefield, "Forest").unwrap();
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.player(P1).life, 43);
}

// CR 608.2b (2026-11-06). Neither player draws when the spell's only
// target has become illegal.
#[test]
fn cr_608_2b_shared_draw_fizzles() {
    let draw = "Name:Test Send Notes\nManaCost:U\nTypes:Instant\n\
        A:SP$ Draw | ValidTgts$ Opponent | Defined$ TargetedAndYou | SpellDescription$ Text.\nOracle:Text.";
    let ward = "Name:Test Close Office\nManaCost:U\nTypes:Enchantment\nK:Flash\n\
        S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
    let mut sc = scenario(&[draw, ward]);
    sc.card(P0, Zone::Hand, "Test Send Notes");
    sc.card(P1, Zone::Hand, "Test Close Office");
    for p in [P0, P1] {
        sc.card(p, Zone::Battlefield, "Island");
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Send Notes")
        .target_player(P1)
        .pay()
        .pass()
        .cast("Test Close Office")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
}

// CR 603.2, 608.2d (2026-11-06). "You may investigate" is a choice
// on resolution. Taking it triggers exactly once even with the doubler.
#[test]
fn cr_603_2_optional_investigation_on_entry() {
    let scout = "Name:Test Librarian\nManaCost:U\nTypes:Creature Wizard\nPT:1/1\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Lead | TriggerDescription$ Text.\n\
        SVar:Lead:DB$ Investigate | Optional$ True\n\
        T:Mode$ Investigated | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
        SVar:Reward:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    let mut sc = scenario(&[scout, DOUBLE]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Test Twofold"]);
    sc.card(P0, Zone::Hand, "Test Librarian");
    let st = sc.build();
    let cat = &st.catalog;
    let text =
        card_model::describe::rules_text_in(cat.get(cat.find("Test Librarian").unwrap()), &|key| {
            cat.find(key).map(|id| cat.get(id))
        })
        .join(" ");
    assert!(
        text.contains("you may investigate.")
            && text.contains("Whenever you investigate,")
            && text.contains("create a Clue token")
            && text.contains("{2}, Sacrifice this token: Draw a card."),
        "{text}"
    );
    let mut s = Script::new(st);
    s.cast("Test Librarian").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("investigate", |_, o| matches!(o, OptionDesc::Accept))
        .pass_all();
    assert_eq!(clues(&s, P0), 2);
    assert_eq!(s.st.player(P0).life, 41);
}

// CR 603.2, 608.2i (2026-11-06). The first time for that player, including
// investigations before this ability existed. A new turn starts a new count
// even for the nonactive player. The additional action cannot trigger itself.
#[test]
fn cr_608_2i_first_investigation_each_turn() {
    let keeper = "Name:Test Early Bird\nManaCost:U\nTypes:Artifact\n\
        T:Mode$ Investigated | ValidPlayer$ You | FirstTime$ True | TriggerZones$ Battlefield | Execute$ Extra | TriggerDescription$ Text.\n\
        SVar:Extra:DB$ Investigate\nOracle:Whenever you investigate for the first time each turn, investigate an additional time.";
    let mut sc = scenario(&[keeper, START, TWICE]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Island", "Island", "Island"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test First Lead",
            "Test First Lead",
            "Test Two Leads",
            "Test Early Bird",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test First Lead")
        .pay()
        .pass_all()
        .cast("Test Early Bird")
        .pay()
        .pass_all()
        .cast("Test First Lead")
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(clues(&s, P0), 2);
    let view = engine_core::view::seat_view(&s.st, engine_core::client::Seat::Spectator);
    assert!(view.players[P0.index()].investigated_this_turn);
    assert!(!view.players[P1.index()].investigated_this_turn);
    for _ in 0..16 {
        if s.st.turn.active == P1 {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, P1);
    let view = engine_core::view::seat_view(&s.st, engine_core::client::Seat::Player(P1));
    assert!(!view.players[P0.index()].investigated_this_turn);
    s.pass().cast("Test Two Leads").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(clues(&s, P0), 4);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(clues(&s, P0), 5);
    let first: Vec<bool> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Investigated {
                player: P0,
                first_this_turn,
            } => Some(*first_this_turn),
            _ => None,
        })
        .collect();
    assert_eq!(first, [true, false, true, false, false]);
}

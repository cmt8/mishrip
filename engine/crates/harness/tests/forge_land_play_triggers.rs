//! D-381. See docs/rules-notes/d381-land-play-triggers.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Path Shrine\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ LandPlayed | ValidCard$ Land | TriggerZones$ Battlefield | Execute$ Feast | TriggerDescription$ Text.\n\
 SVar:Feast:DB$ GainLife | LifeAmount$ 3 | Defined$ TriggeredCardController\nOracle:Text.";
const DROP: &str = "Name:Test Path Shrine\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ LandPlayed | ValidCard$ Land.OppCtrl | OptionalDecider$ You | TriggerZones$ Battlefield | Execute$ Settle | TriggerDescription$ Text.\n\
 SVar:Settle:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1\nOracle:Text.";
const FIELD: &str = "Name:Test Old Trail\nManaCost:no cost\nTypes:Legendary Land\n\
 T:Mode$ LandPlayed | ValidCard$ Land.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ Sacrifice\nOracle:Text.";
const FOX: &str = "Name:Test Royal Fox\nManaCost:0\nTypes:Legendary Creature Fox\nPT:2/2\nOracle:";
const LEGENDS: &str = "Name:Test Path Shrine\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ LandPlayed | ValidCard$ Land.Legendary+YouCtrl | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Feast | TriggerDescription$ Text.\n\
 T:Mode$ SpellCast | ValidCard$ Card.Legendary+YouCtrl | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Feast | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Feast:DB$ GainLife | LifeAmount$ 2\nOracle:Whenever you play a legendary land or cast a legendary spell, gain 2 life.";
const SHOW: &str = "Name:Test Trail Scout\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant | SpellDescription$ Text.\n\
 SVar:Grant:DB$ Effect | StaticAbilities$ Play | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Play:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.\nOracle:Exile the top card of your library. Until end of turn, you may play that card.";

fn setup(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, FIELD, FOX, SHOW], &[]),
        381,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn play(s: &mut Script, card: ObjectId) {
    s.pick("play land", |_, o| *o == OptionDesc::PlayLand { card });
}

#[test]
fn playing_is_a_special_action_and_identifies_the_player() {
    let mut sc = setup(WATCH);
    let watch = sc.card(B, Battlefield, "Test Path Shrine");
    let forest = sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    play(&mut s, forest);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, B);
    assert_eq!(s.st.stack[0].facts.player, Some(A));
    assert_eq!(s.st.player(A).lands_played_this_turn, 1);
    assert!(
        rules_text(s.st.card_def(watch))
            .join(" ")
            .contains("a player plays a land")
    );
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(s.st.player(B).life, 40);
}

#[test]
fn putting_another_land_onto_the_battlefield_is_not_a_play() {
    let mut sc = setup(DROP);
    sc.card(A, Battlefield, "Test Path Shrine");
    sc.card(B, Battlefield, "Test Path Shrine");
    let forest = sc.card(A, Hand, "Forest");
    let island = sc.card(B, Hand, "Island");
    let mut s = Script::new(sc.build());
    play(&mut s, forest);
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, B));
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert!(player_view(&s.st, A).decision.is_none());
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("put", |_, o| *o == OptionDesc::Card { card: island });
        assert!(g.st.stack.is_empty());
        assert!(g.find(B, Battlefield, "Island").is_some());
        assert_eq!(g.st.player(B).lands_played_this_turn, 0);
    }
    assert_eq!(s.count(|e| matches!(e, Event::LandPlayed { .. })), 1);
    assert_eq!(s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn other_excludes_the_source_when_it_is_played() {
    for own in [true, false] {
        let mut sc = setup(WATCH);
        let land = if own {
            sc.card(A, Hand, "Test Old Trail")
        } else {
            sc.card(A, Battlefield, "Test Old Trail");
            sc.card(A, Hand, "Forest")
        };
        let mut s = Script::new(sc.build());
        play(&mut s, land);
        if !own {
            s.pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.find(A, Graveyard, "Test Old Trail").is_some(), !own);
    }
}

#[test]
fn land_plays_keep_their_zone_of_origin() {
    for exile in [false, true] {
        let watch = WATCH.replace("ValidCard$ Land", "ValidCard$ Land | Origin$ Exile");
        let mut sc = setup(&watch);
        sc.card(B, Battlefield, "Test Path Shrine");
        sc.card(A, Hand, "Test Trail Scout");
        sc.card(A, Hand, "Forest");
        let mut s = Script::new(sc.build());
        s.cast("Test Trail Scout").pay().pass_all();
        let land = s
            .find(A, if exile { Exile } else { Hand }, "Forest")
            .unwrap();
        play(&mut s, land);
        assert_eq!(s.st.stack.len(), usize::from(exile));
    }
}

#[test]
fn legendary_land_and_spell_events_are_distinct_alternatives() {
    for name in ["Test Old Trail", "Forest"] {
        let mut sc = setup(LEGENDS);
        sc.card(A, Battlefield, "Test Path Shrine");
        let land = sc.card(A, Hand, name);
        sc.card(A, Hand, "Test Royal Fox");
        let mut s = Script::new(sc.build());
        play(&mut s, land);
        let legend = name != "Forest";
        assert_eq!(s.st.stack.len(), usize::from(legend));
        if legend {
            s.pass_all();
        }
        s.cast("Test Royal Fox").pay();
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all().pass_all();
        assert_eq!(s.st.player(A).life, if legend { 44 } else { 42 });
    }
}

#[test]
fn unsupported_qualifiers_and_players_are_blocked() {
    for field in [
        "Creature",
        "Land.tapped",
        "Land.YouCtrl | ValidActivatingPlayer$ Opponent",
        "Land | Origin$ Battlefield",
        "Land | NotFirstLand$ True",
        "Land | ValidSA$ SpellAbility.MayPlaySource",
    ] {
        let watch = WATCH.replace("ValidCard$ Land", &format!("ValidCard$ {field}"));
        assert!(!forge_test_blockers(&watch).is_empty(), "{field}");
    }
}

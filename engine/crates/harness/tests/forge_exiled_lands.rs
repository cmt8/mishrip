//! D-906. CR 406.3 and 608.2b–d.
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::controller_of,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Shore Guide\nManaCost:0\nTypes:Creature Scout\nPT:1/1\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Dig | TriggerDescription$ Text.\n\
 SVar:Dig:DB$ Dig | DigNum$ 3 | ChangeNum$ All | DestinationZone$ Exile | ValidTgts$ Opponent | SubAbility$ Return\n\
 SVar:Return:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Hidden$ True | ChangeType$ Land.TargetedPlayerOwn | GainControl$ True | ChangeNum$ N\n\
 SVar:N:Count$ValidExile Land.TargetedPlayerOwn\nOracle:When you cast this spell, target opponent exiles the top three cards of their library, then you may put any number of land cards that player owns from exile onto the battlefield under your control.";
const TAPPED: &str = "Name:Test Shore Pool\nManaCost:no cost\nTypes:Land\n\
 R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Sleep | Description$ Text.\n\
 SVar:Sleep:DB$ Tap | Defined$ Self | ETB$ True\nOracle:Test Shore Pool enters tapped.";
const HIDE: &str = "Name:Test Shore Chest\nManaCost:2\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ PayLife<1> | Defined$ TopOfLibrary | Origin$ Library | Destination$ Exile | ExileFaceDown$ True | RememberChanged$ True | SubAbility$ Later | SpellDescription$ Text.\n\
 SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | Execute$ Collect | RememberObjects$ RememberedLKI | TriggerDescription$ Text. | SubAbility$ Finish\n\
 SVar:Collect:DB$ ChangeZone | Origin$ Exile | Destination$ Hand | Defined$ DelayTriggerRememberedLKI\n\
 SVar:Finish:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Pay 1 life: Exile the top card of your library face down. Put that card into your hand at the beginning of your next end step.";
const STOP: &str = "Name:Test Shore Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Counter target spell.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, TAPPED, HIDE, STOP], &[]),
        906,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(A, Hand, &["Test Shore Guide", "Plains"]);
    sc.card(B, Hand, "Test Shore Denial");
    sc
}
#[test]
fn choose_new_and_older_lands_of_the_target_but_no_other_players_cards_or_hidden_lands() {
    let mut sc = setup();
    sc.card(B, Battlefield, "Test Shore Chest");
    sc.card(B, Library, "Test Shore Pool");
    sc.card(B, Library, "Test Shore Guide");
    sc.card(B, Library, "Swamp");
    let old = sc.card(B, Exile, "Island");
    sc.card(B, Exile, "Test Shore Guide");
    sc.card(A, Exile, "Mountain");
    sc.card(C, Exile, "Plains");
    let mut s = Script::new(sc.build());
    s.pass().activate("Test Shore Chest").pay().pass_all();
    let hidden = s.st.delayed[0].objects[0];
    assert_eq!(s.st.object(hidden).face_down, Some(FaceDown::Exiled));
    s.cast("Test Shore Guide").target_player(B);
    let spell = s.st.stack[0].id;
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("any number of land cards that player owns from exile"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(
        (s.kind(), s.who()),
        (
            ChoiceKind::ChooseFrom {
                owner: B,
                zone: Exile
            },
            A
        )
    );
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(player_view(&s.st, C).decision.is_none());
    for viewer in [A, B, C] {
        let view = player_view(&s.st, viewer);
        let card = view.exile.iter().find(|card| card.id == hidden).unwrap();
        assert_eq!(card.card, card_model::CardDefId::FORETOLD);
        assert!(card.underneath.is_none() && view.revealed.iter().all(|card| card.id != hidden));
    }
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    let tapped = s.find(B, Exile, "Test Shore Pool").unwrap();
    let third = s.find(B, Exile, "Forest").unwrap();
    let ids: Vec<_> = s
        .options()
        .iter()
        .map(|o| match o {
            OptionDesc::Card { card } => *card,
            _ => panic!("unexpected option"),
        })
        .collect();
    assert_eq!(ids.len(), 3);
    for id in [old, tapped, third] {
        assert!(ids.contains(&id));
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(
            [tapped, old]
                .map(|id| ids.iter().position(|q| *q == id).unwrap())
                .to_vec(),
        ));
        assert_eq!(g.st.object(third).zone, Exile);
        assert_eq!(g.st.object(hidden).face_down, Some(FaceDown::Exiled));
        for (name, sleep) in [("Test Shore Pool", true), ("Island", false)] {
            let id = g.find(B, Battlefield, name).unwrap();
            assert_eq!(controller_of(&g.st, id), A);
            assert_eq!(g.st.object(id).tapped, sleep);
        }
        g.pass_all();
        assert!(g.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn a_countered_spell_still_has_its_cast_trigger_and_no_lands_need_be_chosen() {
    let mut s = Script::new(setup().build());
    s.cast("Test Shore Guide").target_player(B);
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Shore Denial")
        .target_object(spell)
        .pass_all()
        .pass_all();
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Pick(Vec::new()));
    assert!(s.find(A, Graveyard, "Test Shore Guide").is_some());
    assert!(s.find(B, Battlefield, "Forest").is_none());
    assert_eq!(s.st.zones.exile.len(), 3);
    assert!(s.st.stack.is_empty());
}
#[test]
fn no_public_land_means_no_choice() {
    let mut sc = setup();
    sc.cards(B, Library, &["Test Shore Guide"; 3]);
    let mut s = Script::new(sc.build());
    s.cast("Test Shore Guide").target_player(B).pass_all();
    assert_eq!(s.st.zones.exile.len(), 3);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn refuse_unknown_owners_filters_counts_and_destination_controls() {
    for bad in [
        WATCH.replace("Land.TargetedPlayerOwn", "Land.YouOwn"),
        WATCH.replace(
            "Count$ValidExile Land.TargetedPlayerOwn",
            "Count$ValidExile Land",
        ),
        WATCH.replace("GainControl$ True", "GainControl$ False"),
        WATCH.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        WATCH.replace("ChangeNum$ N", "ChangeNum$ N | Tapped$ True"),
        WATCH.replace("DestinationZone$ Exile", "DestinationZone$ Hand"),
        WATCH.replace("any number of land cards", "one land card"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

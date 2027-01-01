//! D-1211. A single search, reveal and distribution, with one shuffle.
mod knowledge;
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, client::Seat,
    seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SCOUT: &str = "Name:Test Canopy Map\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Library | ChangeType$ Land.Basic+Forest | ChangeNum$ Count | RememberChanged$ True | SubAbility$ First | Shuffle$ False\n\
 SVar:First:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Card.IsRemembered | ChangeNum$ 1 | Mandatory$ True | ForgetChanged$ True | NoLooking$ True | Tapped$ True | Shuffle$ False | SubAbility$ More\n\
 SVar:More:DB$ ChangeZone | Origin$ Library | Destination$ Hand | Defined$ Remembered | NoLooking$ True | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:Count:Count$Compare Written GE2.3.2\n\
 SVar:Written:Count$ValidGraveyard Instant.YouOwn,Sorcery.YouOwn\n\
 Oracle:Find cards and reveal those cards. Put one onto the battlefield tapped, take the others, then shuffle.";
const TABLET: &str = "Name:Test Wide Atlas\nManaCost:1\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ 2 T Sac<1/CARDNAME> | Origin$ Library | Destination$ Library | ChangeType$ Land.Basic,Gate | ChangeNum$ 2 | RememberChanged$ True | Reveal$ True | SubAbility$ First | Shuffle$ False\n\
 SVar:First:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land.IsRemembered,Gate.IsRemembered | ChangeNum$ 1 | Mandatory$ True | ForgetChanged$ True | NoLooking$ True | Tapped$ True | Shuffle$ True | SubAbility$ More\n\
 SVar:More:DB$ ChangeZone | Origin$ Library | Destination$ Hand | Defined$ Remembered | ConditionDefined$ Remembered | ConditionPresent$ Card | ForgetChanged$ True | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Reveal your finds. Put one onto the battlefield tapped, collect the rest, then shuffle.";
const GATE: &str = "Name:Test Fir Gate\nManaCost:no cost\nTypes:Land Gate\nOracle:";
const TREE: &str = "Name:Test Fir Copse\nManaCost:no cost\nTypes:Land Forest\nOracle:";
const FOG: &str =
    "Name:Test Fir Fog\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const SPY: &str = "Name:Test Fir Shade\nManaCost:2\nTypes:Creature Human\nPT:1/3\n\
 S:Mode$ Continuous | Affected$ Opponent | ControlOpponentsSearchingLibrary$ You\n\
 R:Event$ Moved | ValidCard$ Card.OppOwn | FoundSearchingLibrary$ True | Origin$ Library | ReplaceWith$ Mark | ActiveZones$ Battlefield\n\
 SVar:Mark:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | SubAbility$ Allow\n\
 SVar:Allow:DB$ Effect | Duration$ Permanent | StaticAbilities$ Permit | RememberObjects$ ReplacedCard | ForgetOnMoved$ Exile\n\
 SVar:Permit:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlayIgnoreColor$ True\nOracle:Text.";
fn scene(tablet: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCOUT, tablet, GATE, TREE, FOG, SPY], &[]),
        1211,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Test Wide Atlas", "Plains", "Swamp"]);
    sc.card(A, Hand, "Test Canopy Map");
    sc.cards(
        A,
        Library,
        &[
            "Forest",
            "Island",
            "Test Fir Gate",
            "Test Fir Copse",
            "Forest",
            "Forest",
            "Test Fir Fog",
        ],
    );
    sc.library(B, "Forest", 4);
    sc
}
fn public_assignment(s: &Script) {
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Spectator,
        Seat::Everyone,
    ] {
        let mut model = knowledge::Model::new(&s.st, seat);
        for e in &s.events {
            if matches!(e, Event::Revealed { .. }) {
                model.apply(e);
            }
        }
        let v = seat_view(&s.st, seat);
        model.check_view(&s.st, &v);
        let revealed = s
            .events
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Revealed { cards, .. } => Some(cards),
                _ => None,
            })
            .unwrap();
        assert_eq!(v.revealed.len(), revealed.len());
        assert!(v.revealed.iter().all(|o| revealed.contains(&o.id)));
    }
}
fn done(s: &Script) {
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 0);
    assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
    let shuffle = s
        .events
        .iter()
        .position(|e| matches!(e, Event::Shuffled { .. }))
        .unwrap();
    assert!(
        !s.events[shuffle..]
            .iter()
            .any(|e| matches!(e, Event::ZoneChange { from: Library, .. }))
    );
}

#[test]
fn cr_608_2h_spell_count_excludes_the_resolving_spell_and_opposing_cards() {
    for two in [false, true] {
        let mut sc = scene(TABLET);
        sc.card(A, Graveyard, "Test Fir Fog");
        sc.card(if two { A } else { B }, Graveyard, "Test Fir Fog");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Canopy Map").unwrap())).join(" ");
        assert!(
            text.contains("Forest")
                && text.contains("instant or sorcery")
                && text.contains("up to three"),
            "{text}"
        );
        s.cast("Test Canopy Map").pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().len(), 3);
        assert!(
            s.options()
                .iter()
                .all(|o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Forest"))
        );
        let n = if two { 3 } else { 2 };
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: n });
        s.respond(Response::Pick((0..n).collect()));
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        public_assignment(&s);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        assert_eq!(seat_view(&s.st, Seat::Player(B)).revealed.len(), n);
        assert_eq!(s.options().len(), n);
        let offset = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.respond(Response::Pick(vec![1]));
            assert_eq!(g.st.zones.hands[0].len(), n - 1);
            assert!(
                g.st.object(g.find(A, Battlefield, "Forest").unwrap())
                    .tapped
            );
        }
        done(&s);
        assert_eq!(&s.events[offset..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn cr_701_23b_zero_or_one_found_automatically_assigns_the_only_legal_result() {
    for one in [false, true] {
        let mut s = Script::new(scene(TABLET).build());
        s.cast("Test Canopy Map")
            .pass_all()
            .respond(Response::Pick(if one { vec![0] } else { vec![] }));
        done(&s);
        assert_eq!(s.find(A, Battlefield, "Forest").is_some(), one);
        assert!(s.st.zones.hands[0].is_empty());
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. })),
            usize::from(one)
        );
    }
}

#[test]
fn cr_608_2f_the_activated_search_reveals_before_assigning_a_gate_or_basic_land() {
    for gates in [false, true] {
        let basic = TABLET
            .replace(",Gate.IsRemembered", "")
            .replace(",Gate", "");
        let mut s = Script::new(scene(if gates { TABLET } else { &basic }).build());
        s.activate("Test Wide Atlas").pay().pass_all();
        assert!(s.find(A, Graveyard, "Test Wide Atlas").is_some());
        assert_eq!(s.options().len(), if gates { 5 } else { 4 });
        let want = if gates { "Test Fir Gate" } else { "Forest" };
        let indices = [want, "Island"].map(|name| {
            s.options()
                .iter()
                .position(|o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name))
                .unwrap()
        });
        s.respond(Response::Pick(indices.to_vec()));
        assert_eq!(seat_view(&s.st, Seat::Spectator).revealed.len(), 2);
        s.pick(
            "land to enter",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==want),
        );
        assert!(s.st.object(s.find(A, Battlefield, want).unwrap()).tapped);
        assert!(s.find(A, Hand, "Island").is_some());
        done(&s);
    }
}

#[test]
fn cr_724_2_a_controlled_search_redirects_the_finds_before_assignment() {
    let mut sc = scene(TABLET);
    sc.card(B, Battlefield, "Test Fir Shade");
    let mut s = Script::new(sc.build());
    s.cast("Test Canopy Map").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ControlledSearch { owner: A });
    assert_eq!(s.who(), B);
    s.respond(Response::Pick(vec![0, 1]));
    done(&s);
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.find(A, Battlefield, "Forest").is_none());
    assert!(s.st.zones.hands[0].is_empty());
}

#[test]
fn reject_lost_reveal_wrong_binding_and_extra_search() {
    for bad in [
        SCOUT.replace("reveal those cards", "keep your finds hidden"),
        SCOUT.replace("Card.IsRemembered", "Card"),
        SCOUT.replace("GE2.3.2", "GE2.3.0"),
        SCOUT.replace("NoLooking$ True", "NoLooking$ False"),
        TABLET.replace("Mandatory$ True", "Mandatory$ False"),
        TABLET.replace("Gate.IsRemembered", "Creature.IsRemembered"),
        TABLET.replace("Tapped$ True", "Tapped$ False"),
        TABLET.replace("ConditionPresent$ Card", "ConditionPresent$ Gate"),
        TABLET.replace("then shuffle", "then wait"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

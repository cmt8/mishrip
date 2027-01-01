//! D-941. See docs/rules-notes/d941-unattach-search.md.
use card_model::describe::rules_text;
use engine_core::client::{EventView, Seat};
use engine_core::seat_view;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Library};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GEAR: &str = "Test Amber Buckle";
const SEARCH: &str = "Name:Test Amber Buckle\nManaCost:1\nTypes:Artifact Equipment\n\
 S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 2 | Description$ Text.\n\
 A:AB$ ChangeZone | Cost$ 1 G Unattach<CARDNAME/CARDNAME> | ChangeType$ Instant.Blue+cmcLE3,Instant.Green+cmcLE3 | Origin$ Library | Destination$ Library | LibraryPosition$ 0 | ChangeNum$ 1 | Shuffle$ False | RememberChanged$ True | SubAbility$ PlayIt | SpellDescription$ Text.\n\
 SVar:PlayIt:DB$ Play | Defined$ Remembered | Controller$ You | WithoutManaCost$ True | SubAbility$ Mix\n\
 SVar:Mix:DB$ Shuffle | Defined$ You | SubAbility$ Finish\n\
 SVar:Finish:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SCOUT: &str = "Name:Test Amber Scout\nManaCost:G\nTypes:Creature Scout\nPT:1/1\n\
 A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const LAMP: &str = "Name:Test Amber Lamp\nManaCost:1\nTypes:Artifact Creature Construct\nPT:1/1\n\
 A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const BOILER: &str = "Name:Test Amber Boiler\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ Sac<1/Creature> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const AID: &str = "Name:Test Emerald Aid\nManaCost:2 G\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const NEED: &str = "Name:Test Azure Need\nManaCost:U\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Planeswalker | SpellDescription$ Text.\nOracle:Text.";

const SEAL: &str = "Name:Test Amber Seal\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ CantBeCast | Origin$ Graveyard,Library | Description$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Amber Limit\nManaCost:U\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Player.Opponent | AddKeyword$ LimitSearchLibrary | Description$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Amber Break\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn setup(gear: &str) -> Scenario {
    let paid = AID
        .replace("Emerald", "Scarred")
        .replace("SP$ GainLife", "SP$ GainLife | Cost$ 2 G PayLife<1>");
    let red = AID.replace("Emerald", "Ruby").replace("2 G", "R");
    let high = AID.replace("Emerald", "Heavy").replace("2 G", "3 U");
    let slow = AID.replace("Emerald", "Slow").replace("Instant", "Sorcery");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                gear, SCOUT, LAMP, BOILER, AID, NEED, &red, &high, &slow, SEAL, LIMIT, BREAK, &paid,
            ],
            &[],
        ),
        941,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn has(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn pick(s: &mut Script, id: ObjectId) {
    s.pick(
        "card",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==id),
    );
}

#[test]
fn cr_701_3_the_unattached_equipment_cannot_pay_by_detaching_itself() {
    let mut sc = setup(SEARCH);
    sc.cards(A, Battlefield, &["Forest"; 2]);
    let gear = sc.card(A, Battlefield, GEAR);
    sc.card(A, Battlefield, "Test Amber Scout");
    let s = Script::new(sc.build());
    assert!(!has(&s, gear));
}

#[test]
fn cr_601_2g_the_equipment_and_its_host_must_survive_mana_abilities() {
    for extra in [false, true] {
        let mana=SEARCH.replace("Oracle:Text.","A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.");
        let mut sc = setup(&mana);
        let gear = sc.card(A, Battlefield, GEAR);
        let host = sc.card(A, Battlefield, "Test Amber Lamp");
        sc.attach(gear, host);
        sc.cards(A, Battlefield, &["Forest", "Test Amber Boiler"]);
        let spare = extra.then(|| sc.card(A, Battlefield, "Test Amber Lamp"));
        let mut s = Script::new(sc.build());
        // The printed nonmana activation is unavailable if every source
        // for the second mana would remove the Equipment or its host.
        assert_eq!(has(&s, gear), extra);
        if extra {
            s.activate(GEAR).pay();
            let spare = spare.unwrap();
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            assert_eq!(s.options(), [OptionDesc::Card { card: spare }]);
            pick(&mut s, spare);
            s.pay();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(!s.st.still_there(spare));
            assert!(s.st.still_there(host));
            assert_eq!(s.st.object(gear).attached_to, None);
            assert_eq!(s.st.stack.len(), 1);
        }
    }
}

fn start() -> (Script, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut sc = setup(SEARCH);
    let gear = sc.card(A, Battlefield, GEAR);
    let host = sc.card(A, Battlefield, "Test Amber Scout");
    sc.attach(gear, host);
    sc.card(A, Battlefield, "Forest");
    sc.cards(
        A,
        Library,
        &["Test Ruby Aid", "Test Heavy Aid", "Test Slow Aid"],
    );
    let legal = sc.card(A, Library, "Test Emerald Aid");
    let impossible = sc.card(A, Library, "Test Azure Need");
    (Script::new(sc.build()), gear, host, legal, impossible)
}

#[test]
fn cr_602_2b_detachment_is_paid_before_any_search_or_priority() {
    let (mut s, gear, host, legal, impossible) = start();
    let text = rules_text(s.st.card_def(gear)).join(" ");
    assert!(
        text.contains("Unattach this Equipment")
            && text.contains("cast that card without paying its mana cost. Then shuffle"),
        "{text}"
    );
    s.activate(GEAR);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert_eq!(s.st.object(gear).attached_to, Some(host));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.object(gear).attached_to, None);
        assert!(g.st.object(host).tapped);
        assert_eq!(g.st.stack.len(), 1);
        assert!(!has(g, gear));
        assert_eq!(g.count(|e| matches!(e, Event::SearchedLibrary { .. })), 0);
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(g.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(g.options().len(), 2);
        for card in [legal, impossible] {
            assert!(g.options().contains(&OptionDesc::Card { card }));
        }
        assert!(player_view(&g.st, B).decision.is_none());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_608_2g_cast_the_card_before_shuffling_its_library() {
    let (mut s, _, _, legal, _) = start();
    s.activate(GEAR).pay().pass_all();
    pick(&mut s, legal);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.st.object(legal).zone, Library);
    assert!(player_view(&s.st, A).revealed.iter().any(|o| o.id == legal));
    assert!(player_view(&s.st, B).revealed.is_empty());
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), before);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let life = g.st.player(A).life;
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.stack.len(), 1);
        assert!(!g.st.still_there(legal));
        assert_eq!(g.count(|e| matches!(e, Event::SpellCast { .. })), 1);
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(g.st.player(A).life, life);
        g.pass_all();
        assert!(g.find(A, Graveyard, "Test Emerald Aid").is_some());
        assert_eq!(g.st.player(A).life, life + 3);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_701_23b_a_failed_search_or_impossible_cast_still_shuffles() {
    for find in [false, true] {
        let (mut s, _, _, _, impossible) = start();
        s.activate(GEAR).pay().pass_all();
        if find {
            pick(&mut s, impossible);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(impossible).zone, Library);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 0);
    }
}

#[test]
fn unsupported_attachment_or_search_variants_are_rejected() {
    for card in [
        SEARCH.replace("Equipment", "Relic"),
        SEARCH.replace("Unattach<CARDNAME/CARDNAME>", "Unattach<OriginalHost/host>"),
        SEARCH.replace("1 G Unattach", "T Unattach"),
        SEARCH.replace("1 G Unattach", "X G Unattach"),
        SEARCH.replace("1 G Unattach", "Unattach<CARDNAME/CARDNAME> Unattach"),
        SEARCH.replace(
            "WithoutManaCost$ True",
            "WithoutManaCost$ True | Optional$ True",
        ),
        SEARCH.replace("DB$ Shuffle", "DB$ Draw"),
        SEARCH.replace("DB$ Shuffle", "DB$ Shuffle | FutureRule$ True"),
        SEARCH.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        SEARCH.replace("Instant.Blue", "Land.Blue"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn cr_113_7a_search_outlives_the_equipment_and_additional_costs_still_apply() {
    let mut sc = setup(SEARCH);
    let gear = sc.card(A, Battlefield, GEAR);
    let host = sc.card(A, Battlefield, "Test Amber Scout");
    sc.attach(gear, host);
    sc.card(A, Battlefield, "Forest");
    sc.card(B, engine_core::zones::Zone::Hand, "Test Amber Break");
    let found = sc.card(A, Library, "Test Scarred Aid");
    let mut s = Script::new(sc.build());
    s.activate(GEAR).pay().pass();
    s.cast("Test Amber Break").target_object(gear).pass_all();
    assert!(s.find(A, Graveyard, GEAR).is_some());
    s.pass_all();
    let life = s.st.player(A).life;
    pick(&mut s, found);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.player(A).life, life - 1);
    let cast = s
        .events
        .iter()
        .position(|e| matches!(e, Event::SpellCast { player: A, .. }))
        .unwrap();
    let shuffle = s
        .events
        .iter()
        .position(|e| matches!(e, Event::Shuffled { player: A }))
        .unwrap();
    assert!(cast < shuffle);
    s.pass_all();
    assert_eq!(s.st.player(A).life, life + 2);
}

#[test]
fn cr_701_23_a_restricted_search_finds_only_matching_cards_within_the_limit() {
    let mut sc = setup(SEARCH);
    let gear = sc.card(A, Battlefield, GEAR);
    let host = sc.card(A, Battlefield, "Test Amber Scout");
    sc.attach(gear, host);
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Battlefield, "Test Amber Limit");
    sc.card(A, Library, "Test Emerald Aid");
    sc.cards(A, Library, &["Forest"; 3]);
    let first = sc.card(A, Library, "Test Azure Need");
    let mut s = Script::new(sc.build());
    s.activate(GEAR).pay().pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: first }]);
}

#[test]
fn cr_701_23e_different_prohibited_spells_share_the_same_public_result() {
    let mut reports = None;
    for name in ["Test Emerald Aid", "Test Scarred Aid"] {
        let mut sc = setup(SEARCH);
        let gear = sc.card(A, Battlefield, GEAR);
        let host = sc.card(A, Battlefield, "Test Amber Scout");
        sc.attach(gear, host);
        sc.card(A, Battlefield, "Forest");
        sc.card(B, Battlefield, "Test Amber Seal");
        let first = sc.card(A, Library, name);
        let st = sc.build();
        let mut s = Script::new(st.clone());
        s.activate(GEAR).pay().pass_all();
        pick(&mut s, first);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(first).zone, Library);
        let seen = [Seat::Player(B), Seat::Spectator].map(|seat| {
            let events = EventView::new(&st, seat).redact(&s.events);
            (seat_view(&s.st, seat), events)
        });
        if let Some(previous) = &reports {
            assert_eq!(previous, &seen);
        }
        reports = Some(seen);
    }
}

//! D-2040. See docs/rules-notes/d2040-search-named-cards.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SPELL: &str = "Name:Test Winter Sweep\nManaCost:0\nTypes:Instant\n\
 A:SP$ NameCard | Defined$ You | SubAbility$ Find | SpellDescription$ Text.\n\
 SVar:Find:DB$ ChangeZone | Origin$ Graveyard,Hand,Library | ChangeNum$ 3 | Chooser$ You | Hidden$ True | ChangeType$ Card.NamedCard | Destination$ Exile | ValidTgts$ Opponent | DefinedPlayer$ Targeted\nOracle:Text.";
const CHAPTER: &str = "Name:Test Winter Tale\nManaCost:0\nTypes:Enchantment Saga\n\
 K:Chapter:2:NameIt,Life\n\
 SVar:NameIt:DB$ NameCard | Defined$ You | SubAbility$ Find | SpellDescription$ Text.\n\
 SVar:Find:DB$ ChangeZone | Origin$ Graveyard,Hand,Library | ChangeNum$ 3 | Chooser$ You | Hidden$ True | ChangeType$ Card.NamedCard | Destination$ Exile | ValidTgts$ Opponent | DefinedPlayer$ Targeted\n\
 SVar:Life:DB$ GainLife | LifeAmount$ 3 | Defined$ You | SpellDescription$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Winter Lamp\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Player.Opponent | AddKeyword$ LimitSearchLibrary | Description$ Text.\nOracle:Text.";
const SCREEN: &str = "Name:Test Winter Cover\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
 S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const SPLIT: &str = "Name:Test Winter Dawn\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Winter Dusk\nManaCost:B\nTypes:Sorcery\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 1\nOracle:Text.";
const FULL: &str = "Test Winter Dawn // Test Winter Dusk";
const MODAL: &str = "Name:Test Winter Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Winter Bear\nManaCost:G\nTypes:Creature Bear\nPT:2/2\nOracle:";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                SPELL,
                CHAPTER,
                LIMIT,
                SPLIT,
                MODAL,
                SCREEN,
                &linked_search(true),
                &linked_search(false),
                EXTRACT,
            ],
            &[],
        ),
        2040,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &["Test Winter Sweep", "Test Winter Tale"]);
    sc
}
fn start(s: &mut Script, name: &str) {
    s.cast("Test Winter Sweep");
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Player(A)
        }));
    s.target_player(B).pay().pass_all();
    name_it(s, name);
}
fn name_it(s: &mut Script, chosen: &str) {
    assert_eq!(s.kind(), ChoiceKind::ChooseCardName);
    assert!(player_view(&s.st, A).revealed.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::SearchedLibraryOf { .. })), 0);
    s.pick(
        "choose name",
        |_, o| matches!(o,OptionDesc::CardName{name} if name==chosen),
    );
    assert_eq!(
        s.count(
            |e| matches!(e,Event::CardNameChosen{player,name,..} if *player==A && name==chosen)
        ),
        1
    );
    assert_eq!(s.kind(), ChoiceKind::SearchNamedCards { owner: B });
    assert_eq!(s.who(), A);
    assert_eq!(
        s.count(|e| matches!(e,Event::SearchedLibraryOf{player,owner} if *player==A && *owner==B)),
        1
    );
    for p in [B, C] {
        let v = player_view(&s.st, p);
        assert!(v.decision.is_none() && v.revealed.is_empty());
    }
}
fn pick(s: &mut Script, cards: &[ObjectId]) {
    let ids = cards
        .iter()
        .map(|card| {
            s.options()
                .iter()
                .position(|o| *o == OptionDesc::Card { card: *card })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(ids));
    assert_eq!(
        s.count(|e| matches!(e,Event::Shuffled{player} if *player==B)),
        1
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::Shuffled{player} if *player!=B)),
        0
    );
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
}
#[test]
fn one_private_search_spans_the_three_zones_and_uses_one_limit_after_reload() {
    let mut sc = scene();
    let hand = sc.card(B, Hand, "Island");
    let grave = sc.card(B, Graveyard, "Island");
    let library = sc.card(B, Library, "Island");
    let spare = sc.card(B, Hand, "Island");
    let miss = sc.card(B, Hand, "Swamp");
    sc.card(C, Hand, "Island");
    sc.card(A, Graveyard, "Island");
    sc.card(B, Exile, "Island");
    let mut s = Script::new(sc.build());
    let card = s.find(A, Hand, "Test Winter Sweep").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("target opponent's graveyard, hand, and library")
            && text.contains("up to three cards"),
        "{text}"
    );
    start(&mut s, "Island");
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    let v = player_view(&s.st, A);
    assert_eq!(v.revealed.len(), 10);
    assert!(v.revealed.iter().any(|o| o.id == miss));
    assert!(v.revealed.iter().all(|o| o.owner == B));
    assert_eq!(s.options().len(), 4);
    assert!(s.options().contains(&OptionDesc::Card { card: spare }));
    let saved = save_json(&s.st);
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1, 2, 3])).is_err());
    assert_eq!(saved, save_json(&s.st));
    let mut copy = Script::new(load_json(&saved).unwrap());
    for g in [&mut s, &mut copy] {
        pick(g, &[hand, grave, library]);
        assert_eq!(g.st.zones.exile.len(), 4);
        assert_eq!(g.st.zones.hands[B.index()], [spare, miss]);
        assert!(g.find(B, Graveyard, "Island").is_none());
        assert!(g.find(B, Library, "Island").is_none());
        assert!(g.find(C, Hand, "Island").is_some());
        assert!(g.find(A, Graveyard, "Island").is_some());
        assert!(player_view(&g.st, A).revealed.is_empty());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn selecting_nothing_is_legal_even_when_a_public_card_matches() {
    for name in ["Island", "Swamp", "Test Winter Bear"] {
        let mut sc = scene();
        sc.card(B, Graveyard, "Island");
        sc.card(B, Hand, "Test Winter Fox");
        let mut s = Script::new(sc.build());
        start(&mut s, name);
        assert_eq!(s.options().len(), usize::from(name == "Island"));
        assert_eq!(player_view(&s.st, A).revealed.len(), 7);
        pick(&mut s, &[]);
        assert!(s.st.zones.exile.is_empty());
    }
}
#[test]
fn chapter_targets_before_naming_and_the_searcher_obeys_library_limits() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Winter Lamp");
    let hand = sc.card(B, Hand, FULL);
    let grave = sc.card(B, Graveyard, FULL);
    let buried = sc.card(B, Library, FULL);
    sc.library(B, "Swamp", 4);
    let top = sc.card(B, Library, FULL);
    let mut s = Script::new(sc.build());
    s.cast("Test Winter Tale")
        .pay()
        .pass_all()
        .target_player(B)
        .pass_all();
    name_it(&mut s, "Test Winter Dusk");
    assert_eq!(s.options().len(), 3);
    assert!(
        !player_view(&s.st, A)
            .revealed
            .iter()
            .any(|o| o.id == buried)
    );
    assert_eq!(player_view(&s.st, A).revealed.len(), 5);
    pick(&mut s, &[hand, grave, top]);
    assert_eq!(s.st.zones.exile.len(), 3);
    assert_eq!(s.find(B, Library, FULL), Some(buried));
}
#[test]
fn losing_the_target_prevents_naming_searching_and_shuffling() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Winter Cover");
    let mut s = Script::new(sc.build());
    s.cast("Test Winter Sweep").target_player(B).pay().pass();
    s.cast("Test Winter Cover").pay().pass_all().pass_all();
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::CardNameChosen { .. } | Event::SearchedLibraryOf { .. } | Event::Shuffled { .. }
        )),
        0
    );
    assert!(s.st.stack.is_empty());
}
#[test]
fn mismatched_sources_zones_limits_or_followups_remain_blocked() {
    for bad in [
        SPELL.replace("NameCard |", "NameCard | ValidCards$ Card.nonLand |"),
        SPELL.replace("ChangeNum$ 3", "ChangeNum$ 0"),
        SPELL.replace("ChangeNum$ 3", "ChangeNum$ X"),
        SPELL.replace("Chooser$ You", "Chooser$ Targeted"),
        SPELL.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        SPELL.replace("Hidden$ True", "Hidden$ True | Shuffle$ False"),
        SPELL.replace("Graveyard,Hand,Library", "Graveyard,Library"),
        CHAPTER.replace("ChangeType$ Card.NamedCard", "ChangeType$ Card"),
        CHAPTER.replace("DefinedPlayer$ Targeted", "DefinedPlayer$ You"),
        CHAPTER.replace(
            "DefinedPlayer$ Targeted",
            "DefinedPlayer$ Targeted | SubAbility$ Life",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2506. The shared limit and the count from hand are independent.
fn linked_search(artifact: bool) -> String {
    let (start, target, count, clean) = if artifact {
        (
            "Name:Test Winter Dial\nManaCost:2\nTypes:Artifact\nA:AB$ NameCard | Cost$ 2 T Exile<1/CARDNAME> | SorcerySpeed$ True",
            "Opponent | DefinedPlayer$ Targeted",
            "Y",
            " | ClearNamedCard$ True",
        )
    } else {
        (
            "Name:Test Winter Echo\nManaCost:0\nTypes:Sorcery\nA:SP$ NameCard",
            "Player.Opponent",
            "4",
            "",
        )
    };
    format!(
        "{start} | Defined$ You | SubAbility$ Yard | SpellDescription$ Text.\n\
    SVar:Yard:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ {target} | Chooser$ You | ChangeNum$ {count} | ChangeType$ Card.NamedCard | RememberChanged$ True | Hidden$ True | SubAbility$ Grip\n\
    SVar:Grip:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | DefinedPlayer$ Targeted | Chooser$ You | ChangeNum$ Y | ChangeType$ Card.NamedCard | RememberChanged$ True | Imprint$ True | SubAbility$ Book\n\
    SVar:Book:DB$ ChangeZone | Origin$ Library | Destination$ Exile | DefinedPlayer$ Targeted | Chooser$ You | ChangeNum$ Y | ChangeType$ Card.NamedCard | RememberChanged$ True | Shuffle$ True | SubAbility$ Refill\n\
    SVar:Refill:DB$ Draw | Defined$ Targeted | NumCards$ Z | SubAbility$ Finish\n\
    SVar:Finish:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True{clean}\n\
    SVar:X:Remembered$Amount\nSVar:Y:SVar$X/NMinus.4\nSVar:Z:Imprinted$Amount\nOracle:Text."
    )
}
const EXTRACT: &str = "Name:Test Winter Hunt\nManaCost:0\nTypes:Instant\n\
    A:SP$ Pump | TgtZone$ Graveyard | ValidTgts$ Card.nonBasic | RememberObjects$ Targeted | SubAbility$ Yard | SpellDescription$ Text.\n\
    SVar:Yard:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | DefinedPlayer$ TargetedController | Chooser$ You | ChangeNum$ A | ChangeType$ Remembered.sameName | Hidden$ True | SubAbility$ Grip\n\
    SVar:Grip:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | DefinedPlayer$ TargetedController | Chooser$ You | ChangeNum$ B | ChangeType$ Remembered.sameName | SubAbility$ Book\n\
    SVar:Book:DB$ ChangeZone | Origin$ Library | Destination$ Exile | DefinedPlayer$ TargetedController | Chooser$ You | ChangeNum$ C | ChangeType$ Remembered.sameName | Shuffle$ True | SubAbility$ Finish\n\
    SVar:Finish:DB$ Cleanup | ClearRemembered$ True\n\
    SVar:A:TargetedController$CardsInGraveyard\nSVar:B:TargetedController$CardsInHand\nSVar:C:TargetedController$CardsInLibrary\nOracle:Text.";

#[test]
fn linked_search_counts_hand_exiles_only_and_shuffles_before_drawing() {
    for activated in [false, true] {
        let mut sc = scene();
        if activated {
            sc.cards(A, Battlefield, &["Test Winter Dial", "Swamp", "Island"]);
        } else {
            sc.card(A, Hand, "Test Winter Echo");
        }
        let hand = sc.cards(B, Hand, &["Island", "Island"]);
        let grave = sc.card(B, Graveyard, "Island");
        let library = sc.card(B, Library, "Island");
        let spare = sc.card(B, Graveyard, "Island");
        let mut s = Script::new(sc.build());
        if activated {
            s.activate("Test Winter Dial");
        } else {
            s.cast("Test Winter Echo");
        }
        s.target_player(B).pay();
        if activated {
            assert!(s.find(A, Exile, "Test Winter Dial").is_some());
        }
        s.pass_all();
        name_it(&mut s, "Island");
        let saved = save_json(&s.st);
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1, 2, 3, 4])).is_err());
        assert_eq!(saved, save_json(&s.st));
        let mut copy = Script::new(load_json(&saved).unwrap());
        for g in [&mut s, &mut copy] {
            pick(g, &[grave, hand[0], library, hand[1]]);
            assert_eq!(g.st.zones.exile.len(), 4 + usize::from(activated));
            assert_eq!(g.find(B, Graveyard, "Island"), Some(spare));
            assert_eq!(g.st.zones.hands[B.index()].len(), 2);
            assert_eq!(g.count(|e| matches!(e, Event::Drew { .. })), 2);
            let shuffled = g
                .events
                .iter()
                .position(|e| matches!(e, Event::Shuffled { .. }))
                .unwrap();
            let drew = g
                .events
                .iter()
                .position(|e| matches!(e, Event::Drew { .. }))
                .unwrap();
            assert!(shuffled < drew);
            assert!(g.find(B, Hand, "Island").is_none());
        }
        assert_eq!(save_json(&s.st), save_json(&copy.st));
    }
}
#[test]
fn matching_name_can_skip_the_target_and_exile_more_than_four_without_compensation() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Winter Hunt");
    let target = sc.card(B, Graveyard, FULL);
    let basic = sc.card(B, Graveyard, "Island");
    let mut matches = sc.cards(B, Hand, &[FULL; 4]);
    matches.push(sc.card(B, Library, FULL));
    sc.card(C, Hand, FULL);
    let mut s = Script::new(sc.build());
    s.cast("Test Winter Hunt");
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(id)} if *id==basic)));
    s.target_object(target).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchNamedCards { owner: B });
    assert_eq!(s.options().len(), 6);
    assert!(player_view(&s.st, C).revealed.is_empty());
    pick(&mut s, &matches);
    assert_eq!(s.find(B, Graveyard, FULL), Some(target));
    assert_eq!(
        s.count(|e| matches!(e, Event::Drew { .. } | Event::CardNameChosen { .. })),
        0
    );
    assert_eq!(s.st.zones.exile.len(), 5);
}
#[test]
fn invalid_search_links_are_never_dropped() {
    for bad in [
        linked_search(false).replace("NMinus.4", "NMinus.5"),
        linked_search(true).replace("Imprinted$Amount", "Remembered$Amount"),
        linked_search(false).replace("Imprint$ True", "Imprint$ False"),
        linked_search(true).replace("Shuffle$ True", "Shuffle$ False"),
        EXTRACT.replace("CardsInHand", "CardsInGraveyard"),
        EXTRACT.replace("Remembered.sameName", "Card"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn own_graveyard_target_searches_only_its_owner_and_can_be_exiled() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Winter Hunt");
    let target = sc.card(A, Graveyard, "Test Winter Sweep");
    sc.card(B, Hand, "Test Winter Sweep");
    let mut s = Script::new(sc.build());
    s.cast("Test Winter Hunt")
        .target_object(target)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchNamedCards { owner: A });
    assert_eq!(s.options().len(), 2);
    s.pick(
        "its own target",
        |_, o| matches!(o, OptionDesc::Card{card} if *card==target),
    );
    assert!(s.find(A, Exile, "Test Winter Sweep").is_some());
    assert!(s.find(B, Hand, "Test Winter Sweep").is_some());
    assert_eq!(
        s.count(|e| matches!(e,Event::Shuffled{player} if *player==A)),
        1
    );
}
#[test]
fn declining_all_matching_cards_never_pays_out_for_the_hand() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Winter Echo");
    let hand = sc.card(B, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Test Winter Echo").target_player(B).pay().pass_all();
    name_it(&mut s, "Island");
    pick(&mut s, &[]);
    assert_eq!(s.find(B, Hand, "Island"), Some(hand));
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
}
#[test]
fn a_graveyard_target_lost_in_response_cancels_the_entire_search() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Winter Hunt");
    let basic = sc.card(B, Graveyard, "Island");
    let legal = sc.card(B, Graveyard, "Test Winter Tale");
    let mut s = Script::new(sc.build());
    s.cast("Test Winter Hunt").target_object(legal).pay();
    s.cast("Test Winter Sweep")
        .target_player(B)
        .pay()
        .pass_all();
    name_it(&mut s, "Test Winter Tale");
    pick(&mut s, &[legal]);
    s.pass_all();
    assert_eq!(s.find(B, Graveyard, "Island"), Some(basic));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::SearchedLibraryOf { .. })), 1);
}

#[test]
fn d2359_a_barred_searcher_sees_the_hand_and_graveyard_but_no_library_cards() {
    let limit = LIMIT.replace("LimitSearchLibrary", "CantSearchLibrary");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, &limit], &[]),
        2359,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, "Test Winter Sweep");
    sc.card(C, Battlefield, "Test Winter Lamp");
    let hand = sc.card(B, Hand, "Island");
    let miss = sc.card(B, Hand, "Swamp");
    let grave = sc.card(B, Graveyard, "Island");
    let library = sc.card(B, Library, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Test Winter Sweep")
        .target_player(B)
        .pass_all()
        .pick(
            "name",
            |_, o| matches!(o,OptionDesc::CardName{name} if name=="Island"),
        );
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resumed] {
        assert_eq!(g.kind(), ChoiceKind::SearchNamedCards { owner: B });
        assert_eq!(g.options().len(), 2);
        assert!(!g.options().contains(&OptionDesc::Card { card: library }));
        let v = player_view(&g.st, A);
        assert_eq!(v.revealed.len(), 2);
        assert!(v.revealed.iter().all(|c| c.id == hand || c.id == miss));
        assert!(player_view(&g.st, C).revealed.is_empty());
        pick(g, &[hand, grave]);
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::SearchedLibraryOf { .. } | Event::SearchFound { .. }
            )),
            0
        );
        assert!(g.find(B, Library, "Island").is_some());
        assert_eq!(g.st.zones.exile.len(), 2);
    }
}

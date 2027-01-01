//! D-2124. Apply the same control duration to a group and grant escape to a subtype.
use card_model::{CardType, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BOOK: &str = "Test Arctic Story";
const BOOK_DEF:&str="Name:Test Arctic Story
ManaCost:0
Types:Enchantment Saga
K:Chapter:3:Bind,Gift,Stop
SVar:Bind:DB$ Animate | ValidTgts$ Artifact.nonCreature+OppCtrl | TargetMin$ 0 | TargetMax$ All | TargetsForEachPlayer$ True | Defined$ Targeted | Power$ 2 | Toughness$ 5 | Types$ Creature,Artifact,Bird | RemoveCreatureTypes$ True | Keywords$ Defender | Duration$ AsLongAsControl | SpellDescription$ Text.
SVar:All:PlayerCountOpponents$Amount
SVar:Gift:DB$ Token | TokenOwner$ You | TokenScript$ test_fawn | PumpKeywords$ Haste | PumpDuration$ EOT | SpellDescription$ Text.
SVar:Stop:DB$ DestroyAll | ValidCards$ Bird | SubAbility$ Hide | SpellDescription$ Text.
SVar:Hide:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Land
SVar:Land:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | GainControl$ True | SubAbility$ Reset
SVar:Reset:DB$ Cleanup | ClearRemembered$ True
AlternateMode:DoubleFaced
Oracle:I — For each opponent, up to one target noncreature artifact they control becomes a 2/5 Bird artifact creature with defender for as long as you control this Saga.\\nII — Create a creature token. It gains haste until end of turn.\\nIII — Destroy all Birds. Exile this Saga, then return it to the battlefield transformed under your control.

ALTERNATE

Name:Test Arctic Field
ManaCost:no cost
Types:Land
S:Mode$ Continuous | Affected$ Elk.YouOwn | AffectedZone$ Graveyard | AddKeyword$ Escape:CardManaCost ExileFromGrave<2/Card.Other/other> | Description$ Text.
A:AB$ Mana | Cost$ T | Produced$ G | Amount$ X | SpellDescription$ Text.
SVar:X:Count$Valid Elk.YouCtrl
Oracle:Elk cards in your graveyard have escape.\\n{T}: Add {G} for each Elk you control.";
const FAWN: &str = "Name:Test Fawn\nManaCost:no cost\nTypes:Creature Elk\nPT:2/1\nOracle:";
const GEM: &str = "Name:Test Reef Stone\nManaCost:1\nTypes:Kindred Artifact Fish Treasure\nOracle:";
const EGG: &str = "Name:Test Nest\nManaCost:2\nTypes:Kindred Enchantment Bird\nOracle:";
const BOND: &str = "Name:Test Track\nManaCost:G\nTypes:Kindred Enchantment Elk\nOracle:";
const ELK: &str = "Name:Test Young Elk\nManaCost:G\nTypes:Creature Elk\nPT:1/1\nOracle:";
const TAKE: &str = "Name:Test Arctic Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Gain control of target permanent.";
const LORE: &str = "Name:Test Read\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Saga | CounterType$ LORE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[BOOK_DEF, GEM, EGG, BOND, ELK, TAKE, LORE],
            &[("test_fawn", FAWN)],
        ),
        2124,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.cards(
        A,
        Hand,
        &[BOOK, "Test Read", "Test Read", "Test Arctic Theft"],
    );
    sc.card(B, Hand, "Test Arctic Theft");
    sc
}
#[test]
fn cr_205_1b_replace_only_creature_types_then_destroy_all_of_the_new_type() {
    let mut sc = setup();
    let mine = sc.card(A, Battlefield, "Test Reef Stone");
    let fish = sc.card(B, Battlefield, "Test Reef Stone");
    let other = sc.card(C, Battlefield, "Test Reef Stone");
    let nest = sc.card(A, Battlefield, "Test Nest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, BOOK).unwrap())).join(" ");
    assert!(
        text.contains("each opponent")
            && text.contains("up to one target")
            && text.contains("for as long as you control")
            && text.contains("transformed under your control"),
        "{text}"
    );
    s.cast(BOOK).pass_all().target_object(fish);
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut g] {
        s.target_object(other).pass_all();
        let book = s.find(A, Battlefield, BOOK).unwrap();
        assert!(!chars(&s.st, mine).is(CardType::Creature));
        for id in [fish, other] {
            let c = chars(&s.st, id);
            assert!(
                c.is(CardType::Artifact) && c.is(CardType::Kindred) && c.is(CardType::Creature)
            );
            assert!(c.has_subtype("Bird") && !c.has_subtype("Fish") && c.has_subtype("Treasure"));
            assert_eq!((c.power, c.toughness), (Some(2), Some(5)));
            assert!(c.has(Keyword::Defender));
        }
        assert!(
            s.st.continuous
                .iter()
                .any(|e| e.source == book && e.affected.len() == 2)
        );
        s.cast("Test Read")
            .target_object(book)
            .pass_all()
            .pass_all();
        let token = s.find(A, Battlefield, "Test Fawn").unwrap();
        assert!(chars(&s.st, token).has(Keyword::Haste));
        s.cast("Test Read")
            .target_object(book)
            .pass_all()
            .pass_all();
        for gone in [fish, other, nest, book] {
            assert!(!s.st.objects.contains_key(&gone));
        }
        assert!(s.find(A, Graveyard, "Test Nest").is_some());
        assert!(s.find(A, Battlefield, "Test Arctic Field").is_some());
        assert!(s.st.objects.contains_key(&mine));
    }
    assert_eq!(s.st.state_hash(), g.st.state_hash());
}
#[test]
fn cr_514_2_the_second_chapters_haste_expires() {
    let mut sc = setup();
    sc.turn(A, Step::End);
    let book = sc.card(A, Battlefield, BOOK);
    sc.counters(book, CounterKind::LORE, 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Read")
        .target_object(book)
        .pass_all()
        .pass_all();
    let token = s.find(A, Battlefield, "Test Fawn").unwrap();
    assert!(chars(&s.st, token).has(Keyword::Haste));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert!(!chars(&s.st, token).has(Keyword::Haste));
}
#[test]
fn cr_608_2b_only_still_legal_artifacts_are_animated() {
    let mut sc = setup();
    let one = sc.card(B, Battlefield, "Test Reef Stone");
    let two = sc.card(C, Battlefield, "Test Reef Stone");
    let mut s = Script::new(sc.build());
    s.cast(BOOK)
        .pass_all()
        .target_object(one)
        .target_object(two);
    s.cast("Test Arctic Theft")
        .target_object(one)
        .pass_all()
        .pass_all();
    assert!(!chars(&s.st, one).is(CardType::Creature));
    assert!(chars(&s.st, two).is(CardType::Creature));
}
#[test]
fn cr_611_2b_losing_control_before_or_after_resolution_does_not_restart_on_regaining() {
    for before in [true, false] {
        let mut sc = setup();
        let one = sc.card(B, Battlefield, "Test Reef Stone");
        sc.card(C, Battlefield, "Test Reef Stone");
        let mut s = Script::new(sc.build());
        s.cast(BOOK)
            .pass_all()
            .target_object(one)
            .respond(Response::Pick(vec![]));
        let saga = s.find(A, Battlefield, BOOK).unwrap();
        if !before {
            s.pass_all();
            assert!(chars(&s.st, one).is(CardType::Creature));
        }
        s.pass()
            .cast("Test Arctic Theft")
            .target_object(saga)
            .pass_all();
        if before {
            s.pass_all();
        }
        assert!(chars(&s.st, one).has_subtype("Fish"));
        s.cast("Test Arctic Theft").target_object(saga).pass_all();
        assert_eq!(chars(&s.st, saga).controller, A);
        assert!(!chars(&s.st, one).is(CardType::Creature));
    }
}
#[test]
fn cr_110_2a_a_stolen_saga_returns_for_the_chapter_controller_and_grants_subtype_escape() {
    let mut sc = setup();
    let saga = sc.card(B, Battlefield, BOOK);
    sc.counters(saga, CounterKind::LORE, 2);
    let track = sc.card(A, Graveyard, "Test Track");
    let elk = sc.card(A, Graveyard, "Test Young Elk");
    sc.cards(A, Graveyard, &["Test Reef Stone", "Forest"]);
    sc.card(B, Graveyard, "Test Young Elk");
    sc.card(A, Battlefield, "Test Young Elk");
    let mut s = Script::new(sc.build());
    s.cast("Test Arctic Theft").target_object(saga).pass_all();
    s.cast("Test Read").target_object(saga).pass_all();
    s.pass()
        .cast("Test Arctic Theft")
        .target_object(saga)
        .pass_all()
        .pass_all();
    let land = s.find(B, Battlefield, "Test Arctic Field").unwrap();
    assert_eq!(chars(&s.st, land).controller, A);
    let eligible = s
        .options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::CastWith { card, .. } = o {
                Some(*card)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(eligible.len(), 2);
    assert!(eligible.contains(&track) && eligible.contains(&elk));
    s.cast_with("Test Track").pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    assert!(!s.options().contains(&OptionDesc::Card { card: track }));
    s.respond(Response::Pick(vec![0, 1])).pass_all();
    assert!(s.find(A, Battlefield, "Test Track").is_some());
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.st.object(land).tapped);
}
#[test]
fn reject_ambiguous_reference_or_unsupported_escape_scope() {
    for bad in [
        BOOK_DEF.replace("Defined$ Targeted", "Defined$ Self"),
        BOOK_DEF.replace("Elk.YouOwn", "Elk.OppOwn"),
        BOOK_DEF.replace("Elk.YouOwn", "Elk.YouOwn+nonLand"),
        BOOK_DEF.replace("PlayerCountOpponents", "PlayerCountPlayers"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

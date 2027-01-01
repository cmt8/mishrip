//! D-221. Invented Forge scripts. See docs/rules-notes/d221-partner.md.

use card_db::{Source, load_deck_file, validate_commander_deck};
use engine_core::testing::Scenario;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, SetupError,
    new_game_with_partners, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const GREEN: &str = "Name:Test Sprig\nManaCost:G\nTypes:Legendary Creature Plant\nPT:1/2\nK:Partner\nOracle:Partner";
const BLUE: &str = "Name:Test Raindrop\nManaCost:U\nTypes:Legendary Creature Elemental\nPT:1/2\nK:Partner\nOracle:Partner";

#[test]
fn deck_and_setup_count_both_commanders_in_either_order() {
    let cat = forge_test_catalog(&[GREEN, BLUE], &[]);
    let deck=load_deck_file(Source{path:"test.ron",text:r#"DeckFile(name:"Test Pair", commander:Some("Test Sprig"),partner:Some("Test Raindrop"), cards:[(49,"Forest"),(49,"Island")])"#},&cat).unwrap();
    let problems = validate_commander_deck(&cat, &deck);
    assert!(problems.is_empty(), "{problems:?}");
    let setup = |first, second| {
        new_game_with_partners(
            GameConfig::commander(2),
            cat.clone(),
            &[deck.cards.clone(), deck.cards.clone()],
            &[first, second],
            &[second, first],
            221,
        )
    };
    let st = setup(deck.commander, deck.partner).unwrap();
    assert_eq!(st.zones.command.len(), 4);
    assert_eq!(player_view(&st, P0).commanders.len(), 4);
    assert!(st.zones.libraries.iter().all(|l| l.len() == 98));
    assert!(matches!(
        setup(deck.commander, deck.commander),
        Err(SetupError::InvalidCommander(_))
    ));
    assert!(matches!(
        setup(None, deck.commander),
        Err(SetupError::InvalidCommander(_))
    ));
    assert!(matches!(
        setup(deck.commander, cat.find("Forest")),
        Err(SetupError::InvalidCommander(_))
    ));
    let mut bad = deck.clone();
    bad.cards[0] = deck.partner.unwrap();
    assert!(
        validate_commander_deck(&cat, &bad)
            .join(" ")
            .contains("903.5b")
    );
    bad.cards[0] = cat.find("Mountain").unwrap();
    assert!(
        validate_commander_deck(&cat, &bad)
            .join(" ")
            .contains("903.5d")
    );
    bad.partner = None;
    let problems = validate_commander_deck(&cat, &bad).join(" ");
    assert!(problems.contains("903.5a") && problems.contains("Island"));
}

#[test]
fn the_second_commander_does_not_pay_the_first_ones_tax() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GREEN, BLUE], &[]),
        221,
    );
    sc.commander(P0, Zone::Command, "Test Sprig");
    sc.commander(P0, Zone::Command, "Test Raindrop");
    sc.cards(P0, Zone::Battlefield, &["Forest", "Island"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Sprig").pay().pass_all();
    s.cast("Test Raindrop").pay().pass_all();
    assert_eq!(s.st.player(P0).commander_casts.len(), 2);
    for (_, ci) in &s.st.commanders {
        assert_eq!(s.st.player(P0).commander_casts.get(ci), Some(&1));
    }
}

#[test]
fn plain_grouped_and_named_permissions_cannot_be_mixed() {
    let grouped = GREEN.replace("Partner", "Partner:Friends forever");
    let same = BLUE.replace("Partner", "Partner:Friends forever");
    let distinct = BLUE.replace("Partner", "Partner:Survivors");
    let both = BLUE.replace("K:Partner", "K:Partner\nK:Partner:Friends forever");
    let named = GREEN
        .replace("K:Partner", "K:Partner with:Test Raindrop")
        .replace("Oracle:Partner", "Oracle:Partner with Test Raindrop");
    let reciprocal = BLUE
        .replace("K:Partner", "K:Partner with:Test Sprig")
        .replace("Oracle:Partner", "Oracle:Partner with Test Sprig");
    let wrong = BLUE
        .replace("K:Partner", "K:Partner with:Test Other")
        .replace("Oracle:Partner", "Oracle:Partner with Test Other");
    let nonlegend = reciprocal.replace("Legendary ", "");
    for (first, second, ok) in [
        (GREEN, BLUE, true),
        (&grouped, BLUE, false),
        (&grouped, &same, true),
        (&grouped, &distinct, false),
        (GREEN, &both, true),
        (&grouped, &both, true),
        (&named, BLUE, false),
        (&named, &reciprocal, true),
        (&named, &wrong, false),
        (&named, &nonlegend, false),
    ] {
        let cat = forge_test_catalog(&[first, second], &[]);
        let a = cat.get(cat.find("Test Sprig").unwrap());
        let b = cat.get(cat.find("Test Raindrop").unwrap());
        assert_eq!(
            (a.can_partner(b), b.can_partner(a)),
            (ok, ok),
            "{first} and {second}"
        );
    }
}

#[test]
fn backgrounds_doctors_and_explicit_commander_permissions() {
    let bg = "Name:Test Legacy\nManaCost:U\nTypes:Legendary Enchantment Background\nOracle:";
    let pick = GREEN.replace("Partner", "Choose a Background");
    let companion = BLUE.replace("Partner", "Doctor's companion");
    let doctor = "Name:Test Traveler\nManaCost:R\nTypes:Legendary Creature Time Lord Doctor\nPT:2/2\nOracle:";
    let extra = doctor
        .replace("Traveler", "Tourist")
        .replace("Doctor", "Doctor Pilot");
    let changeling = doctor
        .replace("Traveler", "Double")
        .replace("Oracle:", "K:Changeling\nOracle:Changeling");
    let vehicle = "Name:Test Wagon\nManaCost:1\nTypes:Legendary Artifact Vehicle\nPT:2/2\nOracle:";
    let permission = "Name:Test Keep\nManaCost:1\nTypes:Legendary Artifact\nK:CARDNAME can be your commander.\nOracle:Test Keep can be your commander.";
    let cat = forge_test_catalog(
        &[
            bg,
            &pick,
            &companion,
            doctor,
            &extra,
            &changeling,
            vehicle,
            permission,
        ],
        &[],
    );
    let d = |name| cat.get(cat.find(name).unwrap());
    assert!(!d("Test Legacy").can_command());
    assert!(d("Test Keep").can_command() && d("Test Wagon").can_command());
    assert!(d("Test Legacy").can_partner(d("Test Sprig")));
    assert!(!d("Test Legacy").can_partner(d("Test Raindrop")));
    assert!(!d("Test Traveler").can_partner(d("Test Sprig")));
    assert!(d("Test Traveler").can_partner(d("Test Raindrop")));
    assert!(d("Test Raindrop").can_partner(d("Test Traveler")));
    assert!(!d("Test Raindrop").can_partner(d("Test Tourist")));
    assert!(!d("Test Raindrop").can_partner(d("Test Double")));
}

fn search() -> Script {
    let inviter = "Name:Test Inviter\nManaCost:U\nTypes:Creature Bird\nPT:2/2\nK:Partner with:Test Guest, Scout:Test Guest\nOracle:Partner with Test Guest, Scout";
    let guest = "Name:Test Guest, Scout\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nOracle:";
    let short = guest.replace(", Scout", "");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[inviter, guest, &short], &[]),
        221,
    );
    sc.card(P0, Zone::Battlefield, "Island");
    sc.card(P0, Zone::Hand, "Test Inviter");
    sc.card(P0, Zone::Library, "Test Guest, Scout");
    sc.cards(
        P1,
        Zone::Library,
        &["Test Guest, Scout", "Test Guest", "Forest"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Inviter")
        .pay()
        .pass_all()
        .target_player(P1)
        .pass_all();
    assert_eq!(s.who(), P1);
    s
}

#[test]
fn partner_with_the_target_searches_their_own_library_by_full_name() {
    let mut s = search();
    s.pick("search", |_, o| *o == OptionDesc::Accept);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::SearchLibrary, P1));
    assert_eq!(s.options().len(), 1);
    assert!(player_view(&s.st, P0).decision.is_none());
    let OptionDesc::Card { card } = s.options()[0] else {
        panic!()
    };
    assert_eq!(s.name(card), "Test Guest, Scout");
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(P1, Zone::Hand, "Test Guest, Scout").is_some());
    assert!(s.find(P0, Zone::Library, "Test Guest, Scout").is_some());
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::Revealed{player:P1,cards} if cards==&[card]))
    );
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: P1 })), 1);
}

#[test]
fn declining_and_failing_to_find_are_different_choices() {
    for yes in [false, true] {
        let mut s = search();
        if yes {
            s.pick("search", |_, o| *o == OptionDesc::Accept)
                .respond(Response::Pick(vec![]));
        } else {
            s.pick("no search", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { player: P1 })),
            usize::from(yes)
        );
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert!(s.find(P1, Zone::Library, "Test Guest, Scout").is_some());
    }
}

#[test]
fn malformed_permissions_are_blocked() {
    for keyword in [
        "Partner:Other",
        "Partner with:",
        "Partner with:X:Y:Z",
        "Doctor's companion:Other",
        "Choose a Background:Other",
    ] {
        assert!(
            !forge_test_blockers(&GREEN.replace("K:Partner", &format!("K:{keyword}"))).is_empty(),
            "{keyword}"
        );
    }
}

#[test]
fn partner_with_requires_the_oracle_name_and_cannot_mask_other_instructions() {
    let keyword = "Name:Test Invitation\nManaCost:W\nTypes:Creature Bird\nPT:1/1\nK:Partner with:Test Helper\nOracle:Partner with Test Helper";
    assert!(forge_test_blockers(keyword).is_empty());
    for line in [
        "Partner with Test Helper, Reader",
        "Partner with Test Other",
    ] {
        let wrong = keyword.replace("Oracle:Partner with Test Helper", &format!("Oracle:{line}"));
        assert!(
            forge_test_blockers(&wrong)
                .iter()
                .any(|s| s == "oracle:partner with name")
        );
    }
    let extra = format!("{keyword}\\nWhen this creature enters, you may gain 1 life.");
    assert!(
        forge_test_blockers(&extra)
            .iter()
            .any(|s| s == "oracle:says may")
    );
}

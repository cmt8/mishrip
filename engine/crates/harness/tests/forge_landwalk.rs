//! D-353. CR 702.14c. See docs/rules-notes/d353-landwalk.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BODY: &str = "Name:Test Shore Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/3\nOracle:";
const GEAR: &str = "Name:Test Quiet Wings\nManaCost:0\nTypes:Artifact Equipment\n\
    S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Landwalk:Land.nonBasic:Nonbasic land | Description$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Tall Fence\nManaCost:0\nTypes:Instant\n\
    A:SP$ Debuff | ValidTgts$ Creature | AllSuffixKeywords$ walk | SpellDescription$ Text.\nOracle:Text.";
const TIDE: &str = "Name:Test Quiet Tide\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Land | AddType$ Island | Description$ Text.\n\
    S:Mode$ CantAttack | ValidCard$ Creature.withoutFlying+!hasKeywordLandwalk:Island | Description$ Text.\nOracle:Text.";
const SWIMMER: &str =
    "Name:Test Sky Fish\nManaCost:0\nTypes:Creature Fish\nPT:1/3\nK:Landwalk:Island\nOracle:Text.";

fn scene(gear: &str, lands: &[&str]) -> Scenario {
    let mut scripts = vec![gear, BODY, LOSS, TIDE, SWIMMER];
    let lots: Vec<_> = lands
        .iter()
        .enumerate()
        .map(|(i, types)| {
            let cost = if types.contains("Land") {
                "no cost"
            } else {
                "0"
            };
            format!("Name:Test Dune {i}\nManaCost:{cost}\nTypes:{types}\nOracle:")
        })
        .collect();
    scripts.extend(lots.iter().map(String::as_str));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&scripts, &[]),
        353,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    for i in 0..lands.len() {
        sc.card(B, Battlefield, &format!("Test Dune {i}"));
    }
    sc.card(B, Battlefield, "Test Shore Bird");
    sc
}

fn block_offered(s: &mut Script) -> bool {
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    })
    .pass_all();
    s.kind() == ChoiceKind::DeclareBlockers
}

fn can_block(filter: &str, lands: &[&str]) -> bool {
    let gear = GEAR.replace("Land.nonBasic:Nonbasic land", filter);
    let mut sc = scene(&gear, lands);
    let unit = sc.card(A, Battlefield, "Test Shore Bird");
    let item = sc.card(A, Battlefield, "Test Quiet Wings");
    sc.attach(item, unit);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    block_offered(&mut s)
}

#[test]
fn cr_702_14c_only_the_defenders_lands_of_the_right_kind_count() {
    for (filter, matching, other) in [
        (
            "Land.nonBasic:Nonbasic land",
            "Land Island",
            "Basic Land Island",
        ),
        ("Land.Legendary:Legendary land", "Legendary Land", "Land"),
        ("Land.Snow:snow Land", "Snow Land", "Land"),
        ("Land.Artifact:artifact land", "Artifact Land", "Artifact"),
        ("Desert", "Land Desert", "Land Swamp"),
    ] {
        assert!(!can_block(filter, &[matching]), "{filter}");
        assert!(can_block(filter, &[other]), "{filter}");
    }
}

#[test]
fn cr_702_14c_snow_and_swamp_must_be_on_one_land() {
    let test = "Swamp.Snow:snow Swamp";
    assert!(can_block(test, &["Snow Land Island", "Land Swamp"]));
    assert!(!can_block(test, &["Basic Snow Land Swamp"]));
}

#[test]
fn cr_508_1c_exact_islandwalk_filter_and_current_land_type() {
    let mut sc = scene(GEAR, &["Basic Land Forest"]);
    sc.card(A, Battlefield, "Test Quiet Tide");
    sc.card(A, Battlefield, "Test Shore Bird");
    let fish = sc.card(A, Battlefield, "Test Sky Fish");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!(
        s.options(),
        &[OptionDesc::Attack {
            attacker: fish,
            defender: B
        }]
    );
    assert!(!block_offered(&mut s));
}

#[test]
fn cr_613_1f_lose_all_walks_after_grant_and_reload() {
    let mut sc = scene(GEAR, &["Land Island"]);
    let fish = sc.card(A, Battlefield, "Test Sky Fish");
    let gear = sc.card(A, Battlefield, "Test Quiet Wings");
    sc.attach(gear, fish);
    sc.card(A, Hand, "Test Tall Fence");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, fish).keywords.len(), 2);
    s.cast("Test Tall Fence").target_object(fish).pay();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pass_all().pass_all().pass_all();
        assert!(chars(&game.st, fish).keywords.is_empty());
        assert!(block_offered(game));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn unsupported_landwalk_cases_stay_blocked() {
    for k in [
        "ChosenType.Snow",
        "Land.Mountain",
        "Plains.Snow:snow Plains:extra",
    ] {
        assert!(!forge_test_blockers(&GEAR.replace("Land.nonBasic:Nonbasic land", k)).is_empty());
    }
    assert!(
        !forge_test_blockers(
            &TIDE.replace("!hasKeywordLandwalk:Island", "!hasKeywordLandwalk:Other")
        )
        .is_empty()
    );
}

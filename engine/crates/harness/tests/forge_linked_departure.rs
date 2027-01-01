//! D-977. See docs/rules-notes/d977-linked-departure.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Bridge Keeper";
const WING: &str = "Test Bridge Gull";
const KILL: &str = "Test Bridge Fall";
const COPY: &str = "Test Double Call";

const HOST: &str = "Name:Test Bridge Keeper\nManaCost:0\nTypes:Creature Elf\nPT:1/2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | OptionalDecider$ You | Execute$ Cross | TriggerDescription$ Text.\n\
 SVar:Cross:DB$ ChangeZone | ValidTgts$ Creature.Other | Origin$ Battlefield | Destination$ Exile | ForgetOtherRemembered$ True | RememberChanged$ True\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Execute$ Uncross | TriggerDescription$ Text.\n\
 SVar:Uncross:DB$ ChangeZone | Defined$ DirectRemembered | Destination$ Battlefield | Origin$ Exile\nOracle:Text.";
const MANDATORY: &str = "Name:Test Iron Arch\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Cross | TriggerDescription$ Text.\n\
 SVar:Cross:DB$ ChangeZone | ValidTgts$ Permanent.nonLand+Other | Origin$ Battlefield | Destination$ Exile\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Uncross | TriggerDescription$ Text.\n\
 SVar:Uncross:DB$ ChangeZone | Defined$ ExiledWith | Origin$ Exile | Destination$ Battlefield\nOracle:Text.";
const FIELD: &str = "Name:Test Bridge Sweep\nManaCost:0\nTypes:Creature Elf\nPT:2/3\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Cross\n\
 SVar:Cross:DB$ ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ Land\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Execute$ Uncross\n\
 SVar:Uncross:DB$ ChangeZoneAll | ChangeType$ Card.ExiledWithSource | Origin$ Exile | Destination$ Battlefield | Tapped$ True\nOracle:Text.";
const GULL: &str = "Name:Test Bridge Gull\nManaCost:2\nTypes:Creature Bird\nPT:1/3\nOracle:";
const FALL: &str = "Name:Test Bridge Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";
const TWICE: &str = "Name:Test Double Call\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";

fn scene(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[extra, GULL, FALL, TWICE], &[]),
        977,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[KILL, KILL]);
    sc
}
#[test]
fn cr_603_5_and_607_2a_target_first_choose_later_and_return_only_this_group() {
    for take in [false, true] {
        let mut sc = scene(HOST);
        sc.card(A, Hand, NAME);
        sc.card(B, Exile, WING);
        let actual = sc.card(C, Battlefield, WING);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("may exile another target creature")
                && text.contains("leaves the battlefield")
                && text.contains("under its owner's control"),
            "{text}"
        );
        s.cast(NAME).pass_all();
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(actual)
            }]
        );
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        s.target_object(actual).pass_all().pick("choose", |_, o| {
            *o == if take {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(s.st.zones.exile.len(), 1 + usize::from(take));
        s.cast(KILL).target(NAME).pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.zones.exile.len(), 1);
            assert_eq!(g.find(C, Battlefield, WING).unwrap() == actual, !take);
            assert!(g.find(B, Exile, WING).is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_113_7a_departure_can_resolve_before_entry_and_a_fresh_source_has_no_old_links() {
    let mut sc = scene(HOST);
    sc.cards(A, Hand, &[NAME, NAME]);
    let first = sc.card(B, Battlefield, WING);
    let second = sc.card(C, Battlefield, WING);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pass_all()
        .target_object(first)
        .cast(KILL)
        .target(NAME)
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all()
        .pass_all()
        .pick("exile after departure", |_, o| *o == OptionDesc::Accept);
    let left = s.find(B, Exile, WING).unwrap();
    s.cast(NAME)
        .pass_all()
        .target_object(second)
        .pass_all()
        .pick("exile", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.zones.exile.len(), 2);
    s.cast(KILL).target(NAME).pass_all().pass_all();
    assert!(s.find(C, Battlefield, WING).is_some());
    assert_eq!(s.st.zones.exile, [left]);
}
#[test]
fn cr_607_3_copies_contribute_to_the_same_mandatory_return() {
    let mut sc = scene(MANDATORY);
    sc.card(A, Hand, "Test Iron Arch");
    sc.card(A, Battlefield, COPY);
    let first = sc.card(B, Battlefield, WING);
    let second = sc.card(C, Battlefield, WING);
    let mut s = Script::new(sc.build());
    s.cast("Test Iron Arch").pass_all().target_object(first);
    let id = s.st.stack.last().unwrap().id;
    s.activate(COPY)
        .target_object(id)
        .pay()
        .pass_all()
        .target_object(second)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    s.cast(KILL).target("Test Iron Arch").pass_all().pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert!(s.find(B, Battlefield, WING).is_some());
    assert!(s.find(C, Battlefield, WING).is_some());
}
#[test]
fn cr_607_2a_mass_and_multiple_target_exiles_return_tapped() {
    for pair in [false, true] {
        let script = if pair {
            FIELD.replace("ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ Land","ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Land | TargetMin$ 2 | TargetMax$ 2 | RememberTargets$ True | ForgetOtherTargets$ True").replace("ChangeZoneAll | ChangeType$ Card.ExiledWithSource","ChangeZone | Defined$ Remembered")
        } else {
            FIELD.into()
        };
        let mut sc = scene(&script);
        sc.card(A, Hand, "Test Bridge Sweep");
        let one = sc.card(A, Battlefield, "Island");
        let two = sc.card(C, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        s.cast("Test Bridge Sweep").pass_all();
        if pair {
            s.target_object(one).target_object(two);
        }
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), 2);
        s.cast(KILL)
            .target("Test Bridge Sweep")
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.zones.exile.is_empty());
        for (p, name) in [(A, "Island"), (C, "Forest")] {
            assert!(s.st.object(s.find(p, Battlefield, name).unwrap()).tapped);
        }
    }
}
#[test]
fn cr_400_7_mass_exile_counts_control_and_return_uses_ownership() {
    let script = FIELD
        .replace(
            "ChangeType$ Land",
            "ChangeType$ Permanent.YouCtrl+StrictlyOther",
        )
        .replace(" | Tapped$ True", "");
    let mut sc = scene(&script);
    sc.card(A, Hand, "Test Bridge Sweep");
    let borrowed = sc.card(B, Battlefield, WING);
    sc.st.objects.get_mut(&borrowed).unwrap().controller = A;
    let other = sc.card(C, Battlefield, WING);
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Bridge Sweep").pass_all().pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(s.find(C, Battlefield, WING), Some(other));
    assert!(s.find(B, Exile, WING).is_some());
    s.cast(KILL)
        .target("Test Bridge Sweep")
        .pass_all()
        .pass_all();
    let returned = s.find(B, Battlefield, WING).unwrap();
    assert_eq!(s.st.object(returned).controller, B);
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn reject_changed_duration_target_and_destination() {
    for bad in [
        HOST.replace("RememberChanged$ True", "RememberChanged$ False"),
        HOST.replace(
            "ForgetOtherRemembered$ True",
            "ForgetOtherRemembered$ False",
        ),
        HOST.replace("DirectRemembered", "TriggeredCard"),
        HOST.replace("Origin$ Exile", "Origin$ Exile | GainControl$ True"),
        HOST.replace("Creature.Other", "Opponent"),
        HOST.replace(
            "Destination$ Exile",
            "Destination$ Exile | Duration$ UntilHostLeavesPlay",
        ),
        FIELD.replace("Tapped$ True", "Tapped$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2820. CR 113.7a, 400.7, 603.3d, 603.5, 603.6a,c and 607.2a.
// See docs/rules-notes/d2820-landfall-linked-exiles.md.
const TOWER: &str = "Test Bridge Tower";
const LIFT: &str = "Test Bridge Lift";
const SOURCE:&str="Name:Test Bridge Tower
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Store | TriggerDescription$ Text.
SVar:Store:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | ValidTgts$ Permanent.Other+nonLand
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Retrieve | TriggerDescription$ Text.
SVar:Retrieve:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
fn towers() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                SOURCE,
                GULL,
                FALL,
                "Name:Test Bridge Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Land.YouCtrl | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[],
        ),
        2820,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[KILL, KILL, LIFT, LIFT, "Forest"]);
    sc.cards(A, Graveyard, &["Swamp", "Island"]);
    sc
}
#[test]
fn land_entries_accumulate_links_and_a_decline_keeps_earlier_cards() {
    let mut sc = towers();
    let tower = sc.card(A, Battlefield, TOWER);
    let b = sc.card(B, Battlefield, WING);
    let c = sc.card(C, Battlefield, WING);
    sc.card(C, Exile, WING);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(tower)).join(" ").to_lowercase();
    assert!(
        text.contains("land you control")
            && text.contains("may exile")
            && text.contains("nonland permanent"),
        "{text}"
    );
    let card = s.find(A, Hand, "Forest").unwrap();
    s.pick("play land", |_, o| *o == OptionDesc::PlayLand { card });
    assert_eq!(s.options().len(), 2);
    s.target_object(b)
        .pass_all()
        .pick("exile", |_, o| *o == OptionDesc::Accept);
    for (land, choice) in [
        ("Swamp", OptionDesc::Decline),
        ("Island", OptionDesc::Accept),
    ] {
        s.cast(LIFT).target(land).pass_all();
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(c)
            }]
        );
        s.target_object(c)
            .pass_all()
            .pick("choose", |_, o| *o == choice);
    }
    assert_eq!(s.st.zones.exile.len(), 3);
    s.cast(KILL).target_object(tower).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert!(g.find(B, Battlefield, WING).is_some());
        assert!(g.find(C, Battlefield, WING).is_some());
        assert_eq!(g.st.zones.exile.len(), 1);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn each_source_tracks_only_its_own_entrants_and_exiles() {
    let mut sc = towers();
    let a = sc.card(A, Battlefield, TOWER);
    let b = sc.card(B, Battlefield, TOWER);
    sc.card(B, Hand, LIFT);
    sc.card(B, Graveyard, "Mountain");
    let x = sc.card(B, Battlefield, WING);
    let y = sc.card(C, Battlefield, WING);
    let mut s = Script::new(sc.build());
    s.cast(LIFT).target("Swamp").pass_all();
    assert_eq!(s.who(), A);
    s.target_object(x)
        .pass_all()
        .pick("store", |_, o| *o == OptionDesc::Accept);
    s.pass().cast(LIFT).target("Mountain").pass_all();
    assert_eq!(s.who(), B);
    s.target_object(y)
        .pass_all()
        .pick("store", |_, o| *o == OptionDesc::Accept);
    s.cast(KILL).target_object(a).pass_all().pass_all();
    assert!(s.find(B, Battlefield, WING).is_some());
    assert!(s.find(C, Exile, WING).is_some());
    s.cast(KILL).target_object(b).pass_all().pass_all();
    assert!(s.find(C, Battlefield, WING).is_some());
}
#[test]
fn departure_before_a_pending_land_trigger_cannot_return_its_later_exile() {
    let mut sc = towers();
    let a = sc.card(A, Battlefield, TOWER);
    let x = sc.card(B, Battlefield, WING);
    let y = sc.card(C, Battlefield, WING);
    let mut s = Script::new(sc.build());
    s.cast(LIFT)
        .target("Island")
        .pass_all()
        .target_object(x)
        .pass_all()
        .pick("store", |_, o| *o == OptionDesc::Accept);
    s.cast(LIFT).target("Swamp").pass_all().target_object(y);
    s.cast(KILL).target_object(a).pass_all().pass_all();
    assert!(s.find(B, Battlefield, WING).is_some());
    s.pass_all()
        .pick("late exile", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(C, Exile, WING).is_some());
}
#[test]
fn reject_unrelated_landfall_links_or_erasing_prior_exiles() {
    assert_eq!(forge_test_blockers(SOURCE), Vec::<String>::new());
    for bad in [
        SOURCE.replace("Land.YouCtrl", "Land.OppCtrl"),
        SOURCE.replace("Permanent.Other+nonLand", "Permanent.nonLand"),
        SOURCE.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        SOURCE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SOURCE.replace(
            "RememberTargets$ True",
            "RememberTargets$ True | ForgetOtherTargets$ True",
        ),
        SOURCE.replace("Defined$ Remembered", "Defined$ Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

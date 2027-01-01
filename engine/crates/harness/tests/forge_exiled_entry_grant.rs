//! D-1758. See docs/rules-notes/d1758-exiled-entry-grant.md.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Reef Diver";
const FRONT: &str = "Name:Test Reef Diver\nManaCost:0\nTypes:Creature Merfolk\nPT:1/3\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ Leave | OptionalDecider$ You | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Leave:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Watch\n\
SVar:Watch:DB$ Animate | Defined$ Remembered | Duration$ Permanent | Triggers$ Shore | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Shore:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | TriggerZones$ Exile | ValidCard$ Land.YouCtrl | Execute$ Store | TriggerDescription$ Text.\n\
SVar:Store:DB$ PutCounter | Defined$ Self | CounterType$ PEARL | CounterNum$ 1 | RememberAmount$ True | Optional$ True | SubAbility$ Rise\n\
SVar:Rise:DB$ ChangeZone | ConditionCheckSVar$ Placed | ConditionSVarCompare$ LT1 | Defined$ Self | Origin$ Exile | Destination$ Battlefield | RememberLKI$ True | WithCountersType$ P1P1 | WithCountersAmount$ Pearls | SubAbility$ Fetch\n\
SVar:Fetch:DB$ Draw | Defined$ You | NumCards$ Pearls | ConditionCheckSVar$ Placed | ConditionSVarCompare$ LT1 | SubAbility$ End\n\
SVar:Placed:Count$RememberedNumber\nSVar:Pearls:RememberedLKI$CardCounters.PEARL\nOracle:Text.";
const BOAT: &str = "Name:Test Coral Boat\nManaCost:0\nTypes:Artifact Vehicle\nPT:3/4\nK:Crew:1\n\
T:Mode$ DamageDone | ValidSource$ Vehicle.YouCtrl | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Find | TriggerDescription$ Text.\n\
SVar:Find:DB$ Dig | DigNum$ N | ChangeNum$ All | Defined$ TriggeredTarget | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Offer\n\
SVar:N:TriggerCount$DamageAmount\n\
SVar:Offer:DB$ Effect | RememberObjects$ Remembered | Duration$ Permanent | ForgetOnMoved$ Exile | StaticAbilities$ Lands | SubAbility$ End\n\
SVar:Lands:Mode$ Continuous | MayPlay$ True | Affected$ Land.IsRemembered | AffectedZone$ Exile | Secondary$ True | Duration$ Permanent | Description$ Text.\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const CRAFT: &str =
    "Name:Test Reef Craft\nManaCost:0\nTypes:Artifact Creature Vehicle\nPT:3/4\nOracle:";
const TRAIL: &str = "Name:Test Reef Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/2\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Reef Trail\nManaCost:no cost\nTypes:Land\nOracle:";
const RISE: &str = "Name:Test Reef Tide\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Land.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Reef Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Reef Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Reef Guard\nManaCost:0\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Battlefield | ValidCard$ Creature.!token+!wasCast | ReplaceWith$ Out | Description$ Text.\nSVar:Out:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True\nOracle:Text.";
const BAN: &str = "Name:Test Reef Wall\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidCard$ Creature | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let modal = FRONT.replace("Oracle:Text.", "AlternateMode:Modal\nOracle:Text.")
        + "\n\nALTERNATE\n\n"
        + BOAT;
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&modal, RISE, KILL, TAKE, CRAFT, TRAIL, WARD, BAN], &[]),
        1758,
    );
    for p in [A, B] {
        sc.library(p, "Island", 15);
    }
    sc.turn(B, Step::End);
    sc
}
fn exile(s: &mut Script, controller: PlayerId) -> ObjectId {
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, controller);
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, controller));
    s.pick("exile", |_, o| *o == OptionDesc::Accept);
    s.find(A, Exile, NAME).unwrap()
}
fn play(s: &mut Script, card: ObjectId) {
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card });
}
fn choose(s: &mut Script, index: u8) {
    s.pick(
        "choice",
        |_, o| matches!(o,OptionDesc::Instruction{index:i,..} if *i==index),
    );
}
fn pearl() -> CounterKind {
    CounterKind::Named(CounterName::new("pearl").unwrap())
}
#[test]
fn only_the_exiled_object_gains_the_ability_and_can_return_with_zero() {
    let mut sc = setup();
    let original = sc.card(A, Battlefield, NAME);
    sc.card(B, Exile, NAME);
    let land = sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(original)).join(" ");
    assert!(
        text.contains("pearl counter") && text.contains("if this card is exiled"),
        "{text}"
    );
    s.pass_all();
    let id = exile(&mut s, A);
    assert_ne!(id, original);
    s.pass_all().pass_all();
    play(&mut s, land);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let before = s.st.zones.list(Library, A).len();
    choose(&mut s, 1);
    let back = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(chars(&s.st, back).power, Some(1));
    assert_eq!(s.st.zones.list(Library, A).len(), before);
    assert!(s.find(B, Exile, NAME).is_some());
}
#[test]
fn multiple_land_entries_allow_more_markers_or_invalidate_an_older_trigger() {
    for count in [1, 2] {
        let mut sc = setup();
        sc.card(A, Battlefield, NAME);
        let land = sc.card(A, Hand, "Forest");
        sc.cards(A, Graveyard, &["Mountain", "Plains"]);
        sc.card(A, Hand, "Test Reef Tide");
        let mut s = Script::new(sc.build());
        s.pass_all();
        let id = exile(&mut s, A);
        s.pass_all().pass_all();
        play(&mut s, land);
        s.pass_all();
        choose(&mut s, 0);
        assert_eq!(s.st.object(id).counters_of(pearl()), 1);
        s.cast("Test Reef Tide").pass_all();
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        if count == 2 {
            choose(&mut s, 0);
            s.pass_all();
        }
        assert_eq!(s.st.object(id).counters_of(pearl()), count);
        let before = s.st.zones.list(Library, A).len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            choose(g, 1);
            let back = g.find(A, Battlefield, NAME).unwrap();
            assert_eq!(g.st.object(back).counters_of(CounterKind::PlusOne), count);
            assert_eq!(g.st.object(back).counters_of(pearl()), 0);
            if count == 1 {
                g.pass_all();
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.zones.list(Library, A).len(), before - count as usize);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn replacing_the_entry_or_its_counters_does_not_change_the_draw() {
    for redirected in [false, true] {
        let mut sc = setup();
        sc.card(A, Battlefield, NAME);
        sc.card(
            B,
            Battlefield,
            if redirected {
                "Test Reef Guard"
            } else {
                "Test Reef Wall"
            },
        );
        let land = sc.card(A, Hand, "Forest");
        sc.card(A, Graveyard, "Mountain");
        sc.card(A, Hand, "Test Reef Tide");
        let mut s = Script::new(sc.build());
        s.pass_all();
        let original = exile(&mut s, A);
        s.pass_all().pass_all();
        play(&mut s, land);
        s.pass_all();
        choose(&mut s, 0);
        s.cast("Test Reef Tide").pass_all().pass_all();
        let before = s.st.zones.list(Library, A).len();
        choose(&mut s, 1);
        assert_eq!(s.st.zones.list(Library, A).len(), before - 1);
        let back = s
            .find(A, if redirected { Exile } else { Battlefield }, NAME)
            .unwrap();
        assert_ne!(original, back);
        assert_eq!(s.st.object(back).counters_of(CounterKind::PlusOne), 0);
        assert_eq!(s.st.object(back).counters_of(pearl()), 0);
    }
}
#[test]
fn the_owner_controls_the_ability_gained_in_exile() {
    let mut sc = setup();
    sc.turn(A, Step::End);
    let original = sc.card(A, Battlefield, NAME);
    sc.card(B, Hand, "Test Reef Theft");
    let other = sc.card(B, Hand, "Forest");
    sc.card(A, Hand, "Test Reef Tide");
    sc.card(A, Graveyard, "Plains");
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Reef Theft")
        .target_object(original)
        .pass_all()
        .pass_all();
    exile(&mut s, B);
    s.pass_all().pass_all();
    play(&mut s, other);
    assert!(s.st.stack.is_empty());
    s.pass().cast("Test Reef Tide").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    s.pass_all();
    choose(&mut s, 1);
    assert!(s.find(A, Battlefield, NAME).is_some());
}
#[test]
fn if_the_source_left_or_the_owner_declines_no_ability_is_given() {
    for gone in [false, true] {
        let mut sc = setup();
        let original = sc.card(A, Battlefield, NAME);
        sc.card(A, Hand, "Test Reef Storm");
        sc.card(A, Exile, NAME);
        let land = sc.card(A, Hand, "Forest");
        let mut s = Script::new(sc.build());
        s.pass_all();
        if gone {
            s.cast("Test Reef Storm").target_object(original).pass_all();
        }
        s.pass_all();
        if !gone {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        s.pass_all().pass_all();
        play(&mut s, land);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn a_land_face_can_be_played_in_a_main_phase_after_the_vehicle_leaves() {
    for modal in [true, false] {
        let mut sc = setup();
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, NAME);
        sc.card(A, Hand, "Test Reef Storm");
        let attacker = sc.card(A, Battlefield, "Test Reef Craft");
        sc.cards(B, Library, &["Forest", "Test Reef Fox", "Test Reef Theft"]);
        let mut s = Script::new(sc.build());
        s.cast_face("Test Coral Boat").pay().pass_all();
        s.pass_all().pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        let land = s.find(B, Exile, "Forest").unwrap();
        let fox = s.find(B, Exile, "Test Reef Fox").unwrap();
        let opts = |o: &OptionDesc| {
            matches!(o,OptionDesc::PlayLand{card} if *card==land)
                || matches!(o,OptionDesc::PlayLandFace{card,face:1} if *card==fox)
        };
        assert!(!s.has(|_, o| opts(o)));
        let boat =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|&id| id != attacker)
                .unwrap();
        s.cast("Test Reef Storm").target_object(boat).pass_all();
        s.pass_all().pass_all();
        assert_eq!(s.st.turn.step, Step::PostcombatMain);
        assert!(!s.can_cast("Test Reef Fox") && !s.can_cast("Test Reef Theft"));
        assert_eq!(s.options().iter().filter(|o| opts(o)).count(), 2);
        if modal {
            s.play_face("Test Reef Trail");
        } else {
            play(&mut s, land);
        }
        assert_eq!(s.st.zones.list(Exile, B).len(), 2);
        assert!(!s.has(|_, o| opts(o)));
    }
}
#[test]
fn incomplete_links_and_conflicting_durations_stay_blocked() {
    for bad in [
        FRONT.replace("Land.YouCtrl", "Land.OppCtrl"),
        FRONT.replace(
            "RememberedLKI$CardCounters.PEARL",
            "RememberedLKI$CardCounters.TIME",
        ),
        FRONT.replace("WithCountersType$ P1P1", "WithCountersType$ M1M1"),
        FRONT.replace("ConditionSVarCompare$ LT1", "ConditionSVarCompare$ LT2"),
        BOAT.replacen("Duration$ Permanent", "Duration$ UntilEndOfTurn", 1),
        BOAT.replace(
            "Secondary$ True | Duration$ Permanent",
            "Secondary$ True | Duration$ UntilEndOfTurn",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

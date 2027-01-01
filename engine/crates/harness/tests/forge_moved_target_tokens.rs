//! D-470. Invented scripts. See docs/rules-notes/d470-moved-target-tokens.md.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SPELL:&str="Name:Test Change of Season
ManaCost:X U
Types:Sorcery
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | RememberLKI$ True | SubAbility$ Make | SpellDescription$ Text.
SVar:Make:DB$ RepeatEach | DefinedCards$ DirectRemembered | ChangeZoneTable$ True | UseImprinted$ True | RepeatSubAbility$ Create | SubAbility$ Clear
SVar:Create:DB$ Token | TokenScript$ test_beetle | TokenOwner$ ImprintedController
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:X:Count$xPaid
Oracle:Text.";
const GIANT:&str="Name:Test Wrecking Giant
ManaCost:0
Types:Creature Giant
PT:2/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Wreck | TriggerDescription$ You may destroy up to three target noncreature permanents. Create tokens for permanents put into graveyards this way.
SVar:Wreck:DB$ Destroy | TargetMin$ 0 | TargetMax$ 3 | ValidTgts$ Permanent.nonCreature | SubAbility$ Make
SVar:Make:DB$ RepeatEach | RepeatSubAbility$ Create | DefinedCards$ Targeted | ChangeZoneTable$ True
SVar:Create:DB$ Token | TokenScript$ test_beetle | TokenOwner$ RememberedController | ConditionPresent$ Card.inRealZoneGraveyard | ConditionDefined$ Remembered
Oracle:Text.";
const BEETLE: &str =
    "Name:Test Red Beetle\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nOracle:";
const BUG: &str = "Name:Test Gold Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const STONE: &str = "Name:Test Gold Stone\nManaCost:1\nTypes:Artifact\nOracle:";
const IRON: &str =
    "Name:Test Iron Stone\nManaCost:1\nTypes:Artifact\nK:Indestructible\nOracle:Indestructible";
const DOUBLE: &str = "Name:Test Beetle Farm\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const AWAY: &str = "Name:Test Red Gate\nManaCost:2\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Send | Description$ Text.\nSVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const TAKE: &str = "Name:Test Borrow Bug\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RESCUE: &str = "Name:Test Save Bug\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test Hatch\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_beetle | SpellDescription$ Text.\nOracle:Text.";
const XNAME: &str = "Test Change of Season";
const ENTRY: &str = "Test Wrecking Giant";
const MOTH: &str = "Test Gold Moth";
fn setup(giant: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                SPELL,
                giant,
                BUG,
                STONE,
                IRON,
                DOUBLE,
                AWAY,
                TAKE,
                RESCUE,
                MAKE,
                "Name:Test Gilded Bee\nManaCost:2\nTypes:Creature Insect\nPT:2/2\nK:Mutate:1\nOracle:Text.",
            ],
            &[("test_beetle", BEETLE)],
        ),
        470,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island"; 5]);
    sc.cards(
        A,
        Hand,
        &[
            XNAME,
            ENTRY,
            "Test Borrow Bug",
            "Test Save Bug",
            "Test Hatch",
        ],
    );
    sc
}
fn tokens(s: &Script) -> [usize; 3] {
    let mut counts = [0; 3];
    for &id in &s.st.zones.battlefield {
        let o = s.st.object(id);
        if o.is_token {
            assert_eq!(o.owner, o.controller);
            counts[o.owner.index()] += 1;
        }
    }
    counts
}
fn choose(s: &mut Script, ids: &[ObjectId]) {
    let picks = ids
        .iter()
        .map(|id| {
            s.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Object(*id),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(picks)).pay();
}
#[test]
fn each_moved_creature_earns_a_token_for_its_last_controller() {
    let mut sc = setup(GIANT);
    let b = sc.cards(B, Battlefield, &[MOTH; 3]);
    let c = sc.card(C, Battlefield, MOTH);
    sc.card(B, Battlefield, "Test Beetle Farm");
    let mut s = Script::new(sc.build());
    s.cast("Test Borrow Bug").target_object(b[2]).pass_all();
    s.cast(XNAME).x(4);
    choose(&mut s, &[b[0], c, b[2], b[1]]);
    let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut again] {
        g.pass_all();
        assert_eq!(tokens(g), [1, 4, 1]);
        assert_eq!(g.st.zones.exile.len(), 4);
    }
    assert_eq!(save_json(&s.st), save_json(&again.st));
}
#[test]
fn a_target_moved_in_response_does_not_count_but_a_departing_token_does() {
    let mut sc = setup(GIANT);
    let b = sc.card(B, Battlefield, MOTH);
    let mut s = Script::new(sc.build());
    s.cast("Test Hatch").pass_all();
    let token = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).is_token)
        .unwrap();
    s.cast(XNAME).x(2);
    choose(&mut s, &[b, token]);
    s.cast("Test Save Bug")
        .target_object(b)
        .pass_all()
        .pass_all();
    assert_eq!(tokens(&s), [1, 0, 0]);
    assert!(!s.st.objects.contains_key(&token));
    assert!(s.find(B, Hand, MOTH).is_some());
}
#[test]
fn no_move_no_token_including_zero_and_indestructible() {
    let mut sc = setup(GIANT);
    let b = sc.card(B, Battlefield, "Test Gold Stone");
    let iron = sc.card(C, Battlefield, "Test Iron Stone");
    let a = sc.card(A, Battlefield, "Test Gold Stone");
    let mut s = Script::new(sc.build());
    s.cast(XNAME).x(0).pay().pass_all();
    assert_eq!(tokens(&s), [0, 0, 0]);
    s.cast(ENTRY)
        .pass_all()
        .target_object(b)
        .target_object(iron)
        .target_object(a)
        .pass_all();
    assert!(s.st.objects.contains_key(&iron));
    assert_eq!(tokens(&s), [1, 1, 0]);
}
#[test]
fn replacement_to_exile_prevents_the_graveyard_reward() {
    for replace in [true, false] {
        let mut sc = setup(&GIANT.replace("Permanent.nonCreature", "Creature"));
        let b = sc.card(B, Battlefield, MOTH);
        if replace {
            sc.card(A, Battlefield, "Test Red Gate");
        }
        let mut s = Script::new(sc.build());
        s.cast(ENTRY).pass_all().target_object(b);
        assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
        s.respond(Response::Pick(vec![])).pass_all();
        assert_eq!(tokens(&s), [0, usize::from(!replace), 0]);
        assert_eq!(s.st.zones.exile.len(), usize::from(replace));
    }
}
#[test]
fn a_later_optional_choice_is_independent_of_the_number_of_targets() {
    for accept in [false, true] {
        let mut sc = setup(&GIANT.replace(
            "Execute$ Wreck |",
            "Execute$ Wreck | OptionalDecider$ You |",
        ));
        let stone = sc.card(B, Battlefield, "Test Gold Stone");
        let mut s = Script::new(sc.build());
        s.cast(ENTRY)
            .pass_all()
            .target_object(stone)
            .respond(Response::Pick(vec![]))
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        let choice = if accept {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        };
        s.pick("destroy the chosen permanents", |_, o| *o == choice);
        assert_eq!(s.st.objects.contains_key(&stone), !accept);
        assert_eq!(tokens(&s), [0, usize::from(accept), 0]);
    }
}
#[test]
fn reject_mismatched_controller_zone_or_loop() {
    let blockers =
        |script: &str| forge_test_blockers_with_tokens(script, &[("test_beetle", BEETLE)]);
    for good in [GIANT, SPELL, SWEEP] {
        assert!(blockers(good).is_empty());
    }
    for bad in [
        SWEEP.replace("ClearRemembered$ true", "ClearRemembered$ False"),
        SWEEP.replace("ImprintedController", "You"),
        SWEEP.replace("DirectRemembered", "Targeted"),
        SWEEP.replace("ChangeZoneTable$ True", "ChangeZoneTable$ False"),
        SWEEP.replace("RememberDestroyed$ True", "RememberDestroyed$ False"),
        SWEEP.replace("DB$ Token", "DB$ Token | TokenAmount$ 2"),
        GIANT.replace(
            "ConditionPresent$ Card.inRealZoneGraveyard",
            "ConditionPresent$ Card.inRealZoneExile",
        ),
        GIANT.replace("ChangeZoneTable$ True", "ChangeZoneTable$ False"),
        GIANT.replace("RememberedController", "You"),
        SPELL.replace("RememberLKI$ True", "RememberLKI$ False"),
        SPELL.replace("ImprintedController", "You"),
        SPELL.replace("TargetMin$ X", "TargetMin$ 0"),
        SPELL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SPELL.replace("DB$ Token", "DB$ Token | TokenAmount$ 2"),
    ] {
        assert!(!blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2813. CR 122.1c, 608.2h–i, 614.6, 701.8a–c, 702.12b and 731.3c.
// Count destroyed permanents even when another zone gets the card.
const SWEEP:&str="Name:Test Bronze Sunset
ManaCost:0
Types:Instant
A:SP$ DestroyAll | ValidCards$ Artifact,Enchantment | RememberDestroyed$ True | SubAbility$ Follow | SpellDescription$ Text.
SVar:Follow:DB$ RepeatEach | DefinedCards$ DirectRemembered | RepeatSubAbility$ Create | ChangeZoneTable$ True | UseImprinted$ True | SubAbility$ Clear
SVar:Create:DB$ Token | TokenScript$ test_beetle | TokenOwner$ ImprintedController
SVar:Clear:DB$ Cleanup | ClearRemembered$ true
Oracle:Text.";
const SUNSET: &str = "Test Bronze Sunset";
const CLOCK: &str =
    "Name:Test Clockwork Owl\nManaCost:1\nTypes:Artifact Creature Bird\nPT:2/2\nOracle:";
const PRISM: &str = "Name:Test Gold Prism\nManaCost:1\nTypes:Artifact Enchantment\nOracle:";
fn sunset() -> Scenario {
    let live = DOUBLE
        .replace("Test Beetle Farm", "Test Beetle Tender")
        .replace("Types:Enchantment", "Types:Creature Insect\nPT:2/2");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                SWEEP, CLOCK, PRISM, STONE, IRON, DOUBLE, AWAY, TAKE, &live, MAKE,
            ],
            &[("test_beetle", BEETLE)],
        ),
        2813,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Hand, SUNSET);
    sc
}
#[test]
fn one_token_per_destroyed_permanent_for_its_last_controller() {
    use card_model::CounterKind;
    let mut sc = sunset();
    sc.card(A, Hand, "Test Borrow Bug");
    let owl = sc.card(B, Battlefield, "Test Clockwork Owl");
    sc.card(B, Battlefield, "Test Gold Prism");
    sc.card(B, Battlefield, "Test Gold Stone");
    sc.card(C, Battlefield, "Test Iron Stone");
    let shield = sc.card(C, Battlefield, "Test Gold Stone");
    sc.counters(shield, CounterKind::SHIELD, 1);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(s.find(A, Hand, SUNSET).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("artifact")
            && text.contains("enchantment")
            && text.contains("permanent destroyed this way")
            && text.contains("its controller creates"),
        "{text}"
    );
    s.cast("Test Borrow Bug")
        .target_object(owl)
        .pass_all()
        .cast(SUNSET)
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(tokens(&s), [1, 2, 0]);
    assert_eq!(s.st.object(shield).counters_of(CounterKind::SHIELD), 0);
    assert!(s.find(C, Battlefield, "Test Iron Stone").is_some());
    assert!(s.find(B, Graveyard, "Test Clockwork Owl").is_some());
}
#[test]
fn a_changed_destination_still_counts_and_only_a_surviving_doubler_applies() {
    let mut sc = sunset();
    sc.card(A, Battlefield, "Test Red Gate");
    sc.card(B, Battlefield, "Test Clockwork Owl");
    sc.card(B, Battlefield, "Test Beetle Farm");
    sc.card(C, Battlefield, "Test Gold Stone");
    sc.card(C, Battlefield, "Test Beetle Tender");
    let mut s = Script::new(sc.build());
    s.cast(SUNSET);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all().keep_graveyard_order();
        assert_eq!(g.st.zones.exile.len(), 1);
        assert!(g.find(B, Exile, "Test Clockwork Owl").is_some());
        assert_eq!(tokens(g), [1, 2, 2]);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn a_merged_permanent_awards_one_token_even_if_two_cards_leave() {
    let mut sc = sunset();
    let top = sc.card(B, Battlefield, "Test Clockwork Owl");
    let under = sc.card(B, Battlefield, "Test Clockwork Owl");
    let part = engine_core::objects::MergedPart::of(sc.st.object(under));
    sc.st.zones.battlefield.retain(|&id| id != under);
    sc.st.objects.remove(&under);
    sc.st.objects.get_mut(&top).unwrap().merged.push(part);
    let mut s = Script::new(sc.build());
    s.cast(SUNSET).pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::OrderMeld {
            object: top,
            zone: Graveyard
        }
    );
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(tokens(&s), [0, 1, 0]);
    assert_eq!(s.st.zones.list(Graveyard, B).len(), 2);
}
#[test]
fn a_departed_token_counts_and_an_empty_sweep_creates_nothing() {
    let spell = SWEEP.replace("Artifact,Enchantment", "Creature");
    for made in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[&spell, MAKE], &[("test_beetle", BEETLE)]),
            2813,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B, C] {
            sc.library(p, "Forest", 9);
        }
        sc.cards(A, Hand, &[SUNSET, "Test Hatch"]);
        let mut s = Script::new(sc.build());
        if made {
            s.cast("Test Hatch").pass_all();
        }
        let before = s.st.zones.battlefield.clone();
        s.cast(SUNSET).pass_all();
        assert_eq!(tokens(&s), [usize::from(made), 0, 0]);
        assert!(before.iter().all(|id| !s.st.objects.contains_key(id)));
    }
}

// D-2819. CR 731.3c, 608.2h–i. Two cards leave for a single creature.
#[test]
fn merged_creature_earns_one_token() {
    for above in [true, false] {
        let mut sc = setup(GIANT);
        let id = sc.card(A, Battlefield, MOTH);
        sc.card(A, Hand, "Test Gilded Bee");
        let mut s = Script::new(sc.build());
        s.cast_with("Test Gilded Bee")
            .target_object(id)
            .pay()
            .pass_all();
        s.pick("merge", |_, o| *o == OptionDesc::Mutate { above });
        s.cast(XNAME).x(1);
        choose(&mut s, &[id]);
        s.pass_all();
        assert_eq!(
            s.kind(),
            ChoiceKind::OrderMeld {
                object: id,
                zone: Exile
            }
        );
        s.respond(Response::Order(vec![1, 0]));
        assert_eq!(s.st.zones.exile.len(), 2);
        assert_eq!(tokens(&s), [1, 0, 0]);
    }
}

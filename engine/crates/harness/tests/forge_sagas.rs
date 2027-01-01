//! Sagas (D-084): lore counters, chapter abilities, the sacrifice after the final chapter.
//! Invented cards in Forge's format (`K:Chapter`). Rules text: docs/rules-notes/715-sagas.md
//! (CR 715 in this edition; 704.5s, 505.4).

use card_model::{AbilityDef, CounterKind, Trigger};
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

/// "I, II — You gain 2 life. III — Draw two cards."
const SAGA: &str = "Name:Test Chronicle\nManaCost:1 W\nTypes:Enchantment Saga\n\
    K:Chapter:3:DBGain,DBGain,DBDraw\n\
    SVar:DBGain:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ You gain 2 life.\n\
    SVar:DBDraw:DB$ Draw | NumCards$ 2 | SpellDescription$ Draw two cards.\n\
    Oracle:(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\\nI, II — You gain 2 life.\\nIII — Draw two cards.";

/// "If an effect would put one or more counters on a permanent you control,
/// it puts twice that many of those counters on that permanent instead."
const SEASON: &str = "Name:Test Counter Season\nManaCost:2 G\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Repl | Description$ Text.\n\
    SVar:Repl:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
    SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";

const SPREAD: &str = "Name:Test Spread\nManaCost:U\nTypes:Sorcery\n\
    A:SP$ Proliferate | SpellDescription$ Text.\nOracle:Proliferate.";

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 37);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc
}

fn lore(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::LORE)
}

/// Pass priority, and answer anything else with the least it allows, until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("drive_until did not converge");
}

/// Until `player` has priority in their precombat main phase with an empty stack.
fn to_main_of(s: &mut Script, player: PlayerId) {
    drive_until(s, |s| {
        s.st.turn.active == player
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
            && s.st.stack.is_empty()
            && s.st.pending_triggers.is_empty()
    });
}

// CR 715.2, 715.2c (2026-11-06): each chapter symbol is a triggered ability; "I, II — X" is
// two of them. CR 715.3a: a Saga has the intrinsic "enters with a lore counter" ability.
#[test]
fn cr_715_2_chapter_symbols_compile_to_triggered_abilities() {
    let catalog = forge_test_catalog(&[SAGA], &[]);
    let def = catalog.get(catalog.find("Test Chronicle").unwrap());
    let chapters: Vec<u32> = def
        .abilities
        .iter()
        .filter_map(|a| match a {
            AbilityDef::Triggered {
                when: Trigger::Chapter(n),
                ..
            } => Some(*n),
            _ => None,
        })
        .collect();
    assert_eq!(chapters, vec![1, 2, 3]);
    let text = card_model::describe::rules_text(def).join(" / ");
    assert!(
        text.contains("This Saga enters with a lore counter on it.")
            && text.contains("I — You gain 2 life.")
            && text.contains("II — You gain 2 life.")
            && text.contains("III — Draw two cards."),
        "{text}"
    );
}

// CR 715.3a, 122.6, 715.2b (2026-11-06): the Saga enters with a lore counter — counters put
// on as it enters are counters put on it — so chapter I triggers. CR 505.4, 715.3c: as its
// controller's precombat main phase begins (not an opponent's), a lore counter is put on
// it, without the stack, and chapter II triggers. CR 704.5s, 715.4: after chapter III
// triggers the Saga stays until that ability has left the stack, then is sacrificed.
#[test]
fn cr_715_saga_reads_through_its_chapters_and_is_sacrificed() {
    let mut sc = scenario(&[SAGA]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    sc.card(P0, Zone::Hand, "Test Chronicle");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Chronicle").pay().pass_all();
    let saga = s.find(P0, Zone::Battlefield, "Test Chronicle").unwrap();
    assert_eq!(lore(&s, saga), 1);
    assert_eq!(s.st.stack.len(), 1, "chapter I is on the stack");
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 42);

    // P1's turn: nothing for P0's Saga.
    to_main_of(&mut s, P1);
    assert_eq!(lore(&s, saga), 1);
    assert_eq!(s.st.player(P0).life, 42);

    // P0's next precombat main phase: the counter is there before anyone has priority, and
    // chapter II is on the stack once P0 first gets it.
    drive_until(&mut s, |s| {
        s.st.turn.active == P0
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
    });
    assert_eq!(lore(&s, saga), 2);
    assert_eq!(
        s.st.stack.len(),
        1,
        "chapter II, triggered by the turn-based action"
    );
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 44);

    let hand = s.st.zones.hands[P0.index()].len();
    to_main_of(&mut s, P1);
    drive_until(&mut s, |s| {
        s.st.turn.active == P0
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
    });
    // Three lore counters — its final chapter — but chapter III hasn't left the stack.
    assert_eq!(lore(&s, saga), 3);
    assert!(s.st.zones.battlefield.contains(&saga));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    // (One card from the draw step since, two from chapter III.)
    assert_eq!(s.st.zones.hands[P0.index()].len(), hand + 3);
    assert!(!s.st.zones.battlefield.contains(&saga), "sacrificed");
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed { player, .. } if *player == P0)),
        1
    );
    assert_eq!(s.st.player(P0).life, 44, "chapter II triggered only once");
}

// CR 715.3c, 614.16: the precombat lore counter is a turn-based action.
#[test]
fn cr_715_3c_effect_only_does_not_modify_the_turn_action() {
    let mut sc = scenario(&[SAGA, SEASON]);
    let id = sc.card(P0, Zone::Battlefield, "Test Chronicle");
    sc.card(P0, Zone::Battlefield, "Test Counter Season");
    sc.turn(P0, Step::Upkeep);
    let mut s = Script::new(sc.build());
    to_main_of(&mut s, P0);
    assert_eq!(lore(&s, id), 1);
}

// CR 715.2b, 614.1a (2026-11-06): a doubler makes the Saga enter with two lore counters —
// chapters I and II both trigger (the count went from 0 to 2). CR 701.34a: proliferate
// puts a lore counter on it (doubled: two), and chapter III triggers, then 704.5s.
#[test]
fn cr_715_2b_chapters_trigger_for_every_number_the_count_passes() {
    let mut sc = scenario(&[SAGA, SEASON, SPREAD]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Plains", "Plains", "Island", "Test Counter Season"],
    );
    sc.cards(P0, Zone::Hand, &["Test Chronicle", "Test Spread"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Chronicle").pay().pass_all();
    let saga = s.find(P0, Zone::Battlefield, "Test Chronicle").unwrap();
    assert_eq!(lore(&s, saga), 2);
    // Two chapter abilities triggered at once: P0 orders them (CR 603.3b).
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 44);
    let hand = s.st.zones.hands[P0.index()].len();
    s.cast("Test Spread").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Proliferate);
    s.pick("the Saga", |_, o| *o == OptionDesc::Card { card: saga });
    assert_eq!(lore(&s, saga), 4);
    assert_eq!(s.st.stack.len(), 1, "only chapter III: no chapter IV");
    s.pass_all();
    // (Test Spread left the hand; chapter III drew two.)
    assert_eq!(s.st.zones.hands[P0.index()].len(), hand - 1 + 2);
    assert!(!s.st.zones.battlefield.contains(&saga));
}

// CR 702.155, 715.2. The keyword belongs on a Saga with chapters.
#[test]
fn read_ahead_and_chapters_are_blocked_off_a_saga() {
    let ahead = SAGA
        .replace("K:Chapter", "K:Read ahead\nK:Chapter")
        .replace("Types:Enchantment Saga", "Types:Enchantment");
    assert!(
        forge_test_blockers(&ahead)
            .iter()
            .any(|b| b.contains("Read ahead")),
        "{:?}",
        forge_test_blockers(&ahead)
    );
    let not_saga = SAGA.replace("Types:Enchantment Saga", "Types:Enchantment");
    assert!(
        forge_test_blockers(&not_saga)
            .iter()
            .any(|b| b.starts_with("invalid:") && b.contains("chapter ability")),
        "{:?}",
        forge_test_blockers(&not_saga)
    );
}

// D-2220. Taking this price is optional. Its duration follows the
// first matching spell cast and expires even for a normal payment.
const WOODS: &str = "Name:Test Woodland Tale
ManaCost:0
Types:Enchantment Saga
K:Chapter:2:Gift,Grow
SVar:Gift:DB$ Effect | StaticAbilities$ Price | ForgetOnCast$ Creature.Green+YouCtrl,Creature.Red+YouCtrl | SpellDescription$ Text.
SVar:Price:Mode$ Continuous | MayPlay$ True | Affected$ Creature.Green+nonLand,Creature.Red+nonLand | ValidSA$ Spell | MayPlayWithoutManaCost$ True | MayPlayDontGrantZonePermissions$ True | AffectedZone$ Hand,Graveyard,Library,Exile,Command | Description$ Text.
SVar:Grow:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";

fn woodland_tale() -> Script {
    let mut sc = scenario(&[
        WOODS,
        "Name:Test Sun Beast\nManaCost:7 R\nTypes:Creature Beast\nPT:4/4\nOracle:",
        "Name:Test Fern Beast\nManaCost:G\nTypes:Creature Beast\nPT:1/1\nOracle:",
        "Name:Test Fog Beast\nManaCost:U\nTypes:Creature Beast\nPT:1/1\nOracle:",
        "Name:Test Rock Beast\nManaCost:3 R\nTypes:Creature Beast\nPT:2/2\nOracle:",
        "Name:Test Fern Song\nManaCost:G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.",
    ]);
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest", "Forest", "Island"]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Woodland Tale",
            "Test Sun Beast",
            "Test Fern Beast",
            "Test Fog Beast",
            "Test Fern Song",
        ],
    );
    sc.card(P0, Zone::Graveyard, "Test Rock Beast");
    sc.card(P0, Zone::Exile, "Test Rock Beast");
    let mut s = Script::new(sc.build());
    s.cast("Test Woodland Tale").pass_all().pass_all();
    s
}

#[test]
fn next_creature_spell_price_checks_characteristics_and_zone_permission() {
    let mut s = woodland_tale();
    let def =
        s.st.catalog
            .get(s.st.catalog.find("Test Woodland Tale").unwrap());
    let words = card_model::describe::rules_text(def).join(" / ");
    assert!(
        words.contains("green or red creature spell without paying its mana cost this turn"),
        "{words}"
    );
    assert!(!s.can_cast_with("Test Fern Song"));
    assert!(!s.can_cast_with("Test Fog Beast"));
    assert!(!s.can_cast_with("Test Rock Beast"));
    s.cast("Test Fern Song").pay().pass_all();
    s.cast("Test Fog Beast").pay().pass_all();
    assert!(s.can_cast_with("Test Fern Beast"));
    assert!(!s.can_cast("Test Sun Beast"));
    s.cast_with("Test Sun Beast").pass_all();
    assert!(!s.can_cast_with("Test Fern Beast"));
    assert!(s.can_cast("Test Fern Beast"));
}

#[test]
fn paying_normally_or_reaching_cleanup_ends_the_offer() {
    let mut s = woodland_tale();
    assert!(s.can_cast_with("Test Sun Beast"));
    s.cast("Test Fern Beast").pay().pass_all();
    assert!(!s.can_cast_with("Test Sun Beast"));
    let mut s = woodland_tale();
    to_main_of(&mut s, P1);
    to_main_of(&mut s, P0);
    assert!(!s.can_cast_with("Test Sun Beast"));
}

#[test]
fn price_for_next_spell_requires_matching_expiration_and_no_zone_grant() {
    for invalid in [
        WOODS.replace("Creature.Red+YouCtrl", "Creature.Blue+YouCtrl"),
        WOODS.replace("Creature.Red+nonLand", "Creature.Red"),
        WOODS.replace(
            "DontGrantZonePermissions$ True",
            "DontGrantZonePermissions$ False",
        ),
        WOODS.replace("ValidSA$ Spell", "ValidSA$ Spell | MayPlayWithFlash$ True"),
        WOODS.replace(
            "StaticAbilities$ Price",
            "StaticAbilities$ Price | Duration$ Permanent",
        ),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}

// D-2627. CR 122.6, 400.7a, 603.7, 715.3.
const VERSE:&str = "Name:Test Twin Verses
ManaCost:0
Types:Enchantment Creature Saga Wizard
PT:1/3
K:Chapter:3:Read,Run,Run
SVar:Read:DB$ Dig | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant
SVar:Grant:DB$ Effect | StaticAbilities$ Allow | RememberObjects$ Remembered | ForgetOnMoved$ Exile | Duration$ Permanent | SubAbility$ Clean
SVar:Allow:Mode$ Continuous | Affected$ Card.IsRemembered | CheckSVar$ History | AffectedZone$ Exile | MayPlay$ True
SVar:History:Count$CountersAddedThisTurn LORE You Card.EffectSource
SVar:Clean:DB$ Cleanup | ClearRemembered$ True
SVar:Run:DB$ DelayedTrigger | Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | ThisTurn$ True | Execute$ Quicken
SVar:Quicken:DB$ Animate | Defined$ TriggeredCardLKICopy | Keywords$ Haste
Oracle:Exile the top card of your library. During any turn you put a lore counter on this Saga, you may play that card.\\nWhen you next cast a creature spell this turn, it gains haste until end of turn.";
const VERSE_NAME: &str = "Test Twin Verses";
const LIGHT: &str = "Name:Test Lantern Gleam\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const LIGHT_NAME: &str = "Test Lantern Gleam";
const KIT: &str = "Name:Test Swift Kit\nManaCost:0\nTypes:Creature Cat\nPT:1/2\nOracle:";
const KIT_NAME: &str = "Test Swift Kit";
fn verses() -> Scenario {
    let mut sc = scenario(&[VERSE, SEASON, LIGHT, KIT, MARK, DENY, SAGA, LENS]);
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Hand, &[VERSE_NAME, KIT_NAME, KIT_NAME]);
    sc
}
#[test]
fn a_play_window_uses_the_turns_placement_and_survives_the_final_chapter() {
    let mut sc = verses();
    sc.card(P0, Zone::Library, LIGHT_NAME);
    let mut s = Script::new(sc.build());
    s.cast(VERSE_NAME).pass_all().pass_all();
    let saga = s.find(P0, Zone::Battlefield, VERSE_NAME).unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(saga))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("lore counter") && text.contains("next") && text.contains("haste"),
        "{text}"
    );
    assert!(s.can_cast(LIGHT_NAME), "{text}");
    let mut s = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    assert!(s.can_cast(LIGHT_NAME));
    for n in 2..=3 {
        to_main_of(&mut s, P1);
        s.pass();
        assert!(!s.can_cast(LIGHT_NAME));
        to_main_of(&mut s, P0);
        assert_eq!(s.st.still_there(saga), n == 2);
        assert!(s.can_cast(LIGHT_NAME));
    }
    s.cast(LIGHT_NAME).pass_all();
    assert_eq!(s.st.player(P0).life, 41);
}

const MARK: &str = "Name:Test Twin Mark\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Enchantment | CounterType$ LORE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MARK_NAME: &str = "Test Twin Mark";
const DENY: &str = "Name:Test Twin Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Twin Lens\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target triggered ability.";

#[test]
fn entry_under_a_doubler_grants_haste_to_one_spell_and_allows_one_land() {
    use card_model::Keyword;
    use engine_core::layers::chars;
    for countered in [false, true] {
        let mut sc = verses();
        sc.card(P0, Zone::Battlefield, "Test Counter Season");
        sc.card(P1, Zone::Hand, "Test Twin Denial");
        sc.card(P0, Zone::Hand, LIGHT_NAME);
        let mut s = Script::new(sc.build());
        s.cast(VERSE_NAME).pass_all();
        let saga = s.find(P0, Zone::Battlefield, VERSE_NAME).unwrap();
        assert_eq!(lore(&s, saga), 2);
        s.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
        let land = s.find(P0, Zone::Exile, "Forest").unwrap();
        s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: land });
        s.cast(LIGHT_NAME).pass_all().cast(KIT_NAME);
        assert_eq!(s.st.stack.len(), 2);
        let spell = s.st.stack[0].id;
        assert!(!chars(&s.st, spell).has(Keyword::Haste));
        if countered {
            s.pass()
                .cast("Test Twin Denial")
                .target_object(spell)
                .pass_all();
        }
        s.pass_all();
        let swift = if countered {
            assert!(s.find(P0, Zone::Graveyard, KIT_NAME).is_some());
            None
        } else {
            assert!(chars(&s.st, spell).has(Keyword::Haste));
            s.pass_all();
            let kit = s.find(P0, Zone::Battlefield, KIT_NAME).unwrap();
            assert!(chars(&s.st, kit).has(Keyword::Haste));
            Some(kit)
        };
        s.cast(KIT_NAME);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        to_main_of(&mut s, P1);
        if let Some(id) = swift {
            assert!(!chars(&s.st, id).has(Keyword::Haste));
        }
    }
}

#[test]
fn placing_lore_requires_the_permission_controller_and_original_source() {
    let mut sc = verses();
    let other = sc.card(P0, Zone::Battlefield, "Test Chronicle");
    sc.cards(P0, Zone::Hand, &[MARK_NAME; 2]);
    sc.card(P1, Zone::Hand, MARK_NAME);
    sc.card(P0, Zone::Library, LIGHT_NAME);
    let mut s = Script::new(sc.build());
    s.cast(VERSE_NAME).pass_all().pass_all();
    let saga = s.find(P0, Zone::Battlefield, VERSE_NAME).unwrap();
    to_main_of(&mut s, P1);
    s.cast(MARK_NAME).target_object(saga).pass_all().pass_all();
    assert!(!s.can_cast(LIGHT_NAME));
    s.pass();
    assert!(!s.can_cast(LIGHT_NAME));
    s.cast(MARK_NAME).target_object(other).pass_all().pass_all();
    s.pass();
    assert!(!s.can_cast(LIGHT_NAME));
    s.cast(MARK_NAME).target_object(saga).pass_all();
    s.pass();
    assert!(s.can_cast(LIGHT_NAME));
}
#[test]
fn the_controller_of_a_copied_chapter_needs_their_own_lore_placement() {
    let mut sc = verses();
    sc.card(P1, Zone::Battlefield, "Test Twin Lens");
    sc.card(P1, Zone::Hand, MARK_NAME);
    sc.card(P1, Zone::Library, LIGHT_NAME);
    let mut s = Script::new(sc.build());
    s.cast(VERSE_NAME).pass_all();
    let saga = s.find(P0, Zone::Battlefield, VERSE_NAME).unwrap();
    let trigger = s.st.stack[0].id;
    s.pass()
        .activate("Test Twin Lens")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(P1, Zone::Exile, LIGHT_NAME).is_some());
    s.pass();
    assert!(!s.can_cast(LIGHT_NAME));
    s.cast(MARK_NAME).target_object(saga).pass_all().pass();
    assert!(s.can_cast(LIGHT_NAME));
}
#[test]
fn lore_history_is_recorded_for_any_recipient_only_in_decks_with_a_watcher() {
    for watching in [false, true] {
        let mut sc = scenario(&[VERSE, MARK, SAGA]);
        sc.turn(P0, Step::PostcombatMain);
        let id = sc.card(P0, Zone::Battlefield, "Test Chronicle");
        if watching {
            sc.card(P1, Zone::Library, VERSE_NAME);
        }
        sc.card(P0, Zone::Hand, MARK_NAME);
        let mut s = Script::new(sc.build());
        s.cast(MARK_NAME).target_object(id).pass_all();
        let saved = serde_json::to_value(&s.st.turn).unwrap();
        if watching {
            assert_eq!(saved["lore_placements"], serde_json::json!([[P0, id]]));
        } else {
            assert!(saved.get("lore_placements").is_none());
        }
        let restored = harness::load_json(&harness::save_json(&s.st)).unwrap();
        assert_eq!(s.st.state_hash(), restored.state_hash());
    }
}
#[test]
fn these_grants_require_the_right_source_placer_threshold_and_duration() {
    assert!(forge_test_blockers(VERSE).is_empty());
    for bad in [
        VERSE.replace("LORE You", "LORE Player"),
        VERSE.replace("Card.EffectSource", "Card.Self"),
        VERSE.replace(
            "CheckSVar$ History",
            "CheckSVar$ History | SVarCompare$ GE2",
        ),
        VERSE.replace("ThisTurn$ True", "ThisTurn$ False"),
        VERSE.replace("Keywords$ Haste", "Keywords$ Haste | Duration$ Permanent"),
        VERSE.replace("TriggeredCardLKICopy", "Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

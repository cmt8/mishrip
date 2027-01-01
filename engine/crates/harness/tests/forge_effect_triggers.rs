//! Delayed triggered abilities with a stated duration (D-106, Forge's `Effect` with
//! `Triggers$`): "whenever you cast a creature spell this turn, draw a card", "until end of
//! turn, whenever a creature dies, you gain 1 life", "whenever that creature is dealt damage
//! this turn …". Invented cards in Forge's format, compiled the way real ones are, then
//! played. Rules text: docs/rules-notes/d106-reflexive-and-lasting-triggers.md (CR 603.7,
//! 603.7a–e, 113.7a, 611.2a, 514.2).

use engine_core::client::{EventView, Seat};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 43);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn text(cards: &[&str], name: &str) -> String {
    let cat = forge_test_catalog(cards, &[]);
    card_model::describe::rules_text(cat.get(cat.find(name).unwrap())).join(" / ")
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

fn main_phase_of(s: &mut Script, p: PlayerId) {
    drive_until(s, |s| {
        s.st.turn.active == p
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
            && s.st.stack.is_empty()
    });
}

/// "Whenever you cast a creature spell this turn, draw a card."
fn glimpse() -> String {
    card(
        "Test Glimpse",
        "G",
        "Sorcery",
        "A:SP$ Effect | Triggers$ CreatureSpell | SpellDescription$ Text.\n\
         SVar:CreatureSpell:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | Execute$ TrigDraw | TriggerZones$ Command | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw | Defined$ You | NumCards$ 1",
        "This turn, each creature spell you cast draws you a card.",
    )
}

fn elf() -> String {
    card("Test Glade Imp", "G", "Creature Elf", "PT:1/1", "")
}

fn hand(s: &Script, p: PlayerId) -> usize {
    s.st.zones.list(Zone::Hand, p).len()
}

// CR 603.7b (2026-11-06): "A delayed triggered ability will trigger only once—the next time
// its trigger event occurs—unless it has a stated duration, such as “this turn.”" — with
// one, every time; CR 603.7d: its controller is the spell's controller, and it works though
// the spell is gone (it is on no object). CR 514.2: "this turn" effects end at cleanup.
#[test]
fn cr_603_7b_every_time_this_turn() {
    assert_eq!(
        text(&[&glimpse()], "Test Glimpse"),
        "Whenever you cast a creature spell this turn, draw a card."
    );
    let mut sc = scenario(&[&glimpse(), &elf()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Forest", "Forest", "Forest", "Forest"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Glimpse",
            "Test Glade Imp",
            "Test Glade Imp",
            "Test Glade Imp",
        ],
    );
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Glimpse").pay().pass_all();
    // Every seat sees it waiting, and was told it was made.
    for seat in [P0, P1] {
        let v = player_view(&s.st, seat);
        assert_eq!(v.delayed.len(), 1, "{seat:?}");
        let d = &v.delayed[0];
        assert!(d.every_time && d.until_end_of_turn && !d.from_next_turn);
        assert_eq!(d.controller, P0);
        assert_eq!(
            d.source, None,
            "the sorcery is gone (a new object in the graveyard)"
        );
    }
    let seen = EventView::new(&st0, Seat::Player(P1)).redact(&s.events);
    let ability = seen
        .iter()
        .find_map(|e| match e {
            Event::DelayedCreated {
                controller,
                ability,
                ..
            } if *controller == P0 => Some(*ability),
            _ => None,
        })
        .expect("the opponent is told");
    assert_eq!(ability, player_view(&s.st, P1).delayed[0].ability);
    // Two creature spells: two cards.
    let before = hand(&s, P0);
    s.cast("Test Glade Imp").pay();
    s.pass_all();
    s.pass_all();
    s.cast("Test Glade Imp").pay();
    s.pass_all();
    s.pass_all();
    assert_eq!(hand(&s, P0), before - 2 + 2, "one card for each");
    // Which triggered is told by `Triggered`'s ability.
    assert_eq!(
        s.count(|e| matches!(e, Event::Triggered { ability: a, .. } if *a == ability)),
        2
    );
    // Its turn is over: gone.
    main_phase_of(&mut s, P1);
    assert!(player_view(&s.st, P0).delayed.is_empty());
    assert!(s.st.delayed.is_empty());
    main_phase_of(&mut s, P0);
    let before = hand(&s, P0);
    s.cast("Test Glade Imp").pay();
    s.pass_all();
    s.pass_all();
    assert_eq!(hand(&s, P0), before - 1, "no card the next turn");
}

// "Until end of turn, whenever a creature dies, you gain 1 life": a look-back trigger
// (CR 603.10a) works from it too, once for each creature; CR 603.7a: not for what died
// before it was made.
#[test]
fn cr_603_7b_whenever_a_creature_dies_this_turn() {
    let frenzy = card(
        "Test Frenzy",
        "3 B",
        "Sorcery",
        "A:SP$ Destroy | ValidTgts$ Creature | TgtPrompt$ Select target creature | SubAbility$ DBEffect | SpellDescription$ Text.\n\
         SVar:DBEffect:DB$ Effect | Triggers$ TrigDies\n\
         SVar:TrigDies:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature | Execute$ TrigGainLife | TriggerDescription$ Text.\n\
         SVar:TrigGainLife:DB$ GainLife | LifeAmount$ 1",
        "Destroy target creature. Whenever a creature dies this turn, you gain 1 life.",
    );
    assert_eq!(
        text(&[&frenzy], "Test Frenzy"),
        "Destroy target creature. Whenever a creature dies this turn, you gain 1 life."
    );
    let wrath = card(
        "Test Wrath",
        "B",
        "Instant",
        "A:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.",
        "Destroy all creatures.",
    );
    let mut sc = scenario(&[&frenzy, &wrath, &elf()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Swamp", "Swamp", "Swamp", "Swamp", "Swamp"],
    );
    sc.cards(
        P1,
        Zone::Battlefield,
        &["Test Glade Imp", "Test Glade Imp", "Test Glade Imp"],
    );
    sc.cards(P0, Zone::Hand, &["Test Frenzy", "Test Wrath"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Frenzy")
        .target("Test Glade Imp")
        .pay()
        .pass_all();
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.stack.is_empty()
    });
    assert_eq!(
        s.st.player(P0).life,
        40,
        "the first died before it was made"
    );
    s.cast("Test Wrath").pay().pass_all();
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.stack.is_empty()
    });
    assert_eq!(s.st.player(P0).life, 42, "once for each creature");
}

// "Choose target creature. Whenever that creature is dealt damage this turn, you gain that
// much life": what it is about is fixed as it is made (CR 603.7c); damage to another
// creature doesn't count.
#[test]
fn cr_603_7c_whenever_that_creature_is_dealt_damage() {
    let glyph = card(
        "Test Glyph",
        "W",
        "Instant",
        "A:SP$ Effect | ValidTgts$ Creature | TgtPrompt$ Select target creature | Triggers$ TrigDamage | RememberObjects$ Targeted | ExileOnMoved$ Battlefield | SpellDescription$ Text.\n\
         SVar:TrigDamage:Mode$ DamageDone | ValidTarget$ Creature.IsRemembered | Execute$ TrigGainLife | TriggerDescription$ Text.\n\
         SVar:TrigGainLife:DB$ GainLife | LifeAmount$ X | Defined$ You\n\
         SVar:X:TriggerCount$DamageAmount",
        "Choose target creature. Whenever that creature is dealt damage this turn, you gain that much life.",
    );
    let shock = card(
        "Test Glyph Bolt",
        "R",
        "Instant",
        "A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.",
        "Test Glyph Bolt deals 2 damage to any target.",
    );
    assert_eq!(
        text(&[&glyph], "Test Glyph"),
        "Choose target creature. Whenever that permanent is dealt damage this turn, you gain \
         that much life."
    );
    let wall = card("Test Glyph Wall", "1 W", "Creature Wall", "PT:0/5", "");
    let mut sc = scenario(&[&glyph, &shock, &wall]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Plains", "Mountain", "Mountain", "Test Glyph Wall"],
    );
    sc.cards(P1, Zone::Battlefield, &["Test Glyph Wall"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Glyph", "Test Glyph Bolt", "Test Glyph Bolt"],
    );
    let mut s = Script::new(sc.build());
    let mine = s.find(P0, Zone::Battlefield, "Test Glyph Wall").unwrap();
    let theirs = s.find(P1, Zone::Battlefield, "Test Glyph Wall").unwrap();
    s.cast("Test Glyph").target_object(mine).pay().pass_all();
    assert_eq!(player_view(&s.st, P1).delayed[0].objects, vec![mine]);
    s.cast("Test Glyph Bolt")
        .target_object(theirs)
        .pay()
        .pass_all();
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.stack.is_empty()
    });
    assert_eq!(s.st.player(P0).life, 40, "another creature");
    s.cast("Test Glyph Bolt")
        .target_object(mine)
        .pay()
        .pass_all();
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.stack.is_empty()
    });
    assert_eq!(s.st.player(P0).life, 42, "that creature: that much");
}

// CR 611.2a: with no duration stated ("for the rest of the game", Forge's `Permanent`), it
// lasts until the end of the game: it still triggers in later turns.
#[test]
fn cr_611_2a_for_the_rest_of_the_game() {
    let pact = card(
        "Test Pact",
        "G",
        "Sorcery",
        "A:SP$ Effect | Duration$ Permanent | Triggers$ CreatureSpell | SpellDescription$ Text.\n\
         SVar:CreatureSpell:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | Execute$ TrigGain | TriggerZones$ Command | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1",
        "For the rest of the game, whenever you cast a creature spell, you gain 1 life.",
    );
    assert_eq!(
        text(&[&pact], "Test Pact"),
        "For the rest of the game, whenever you cast a creature spell, you gain 1 life."
    );
    let mut sc = scenario(&[&pact, &elf()]);
    sc.cards(P0, Zone::Battlefield, &["Forest", "Forest"]);
    sc.cards(P0, Zone::Hand, &["Test Pact", "Test Glade Imp"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Pact").pay().pass_all();
    main_phase_of(&mut s, P1);
    main_phase_of(&mut s, P0);
    assert_eq!(player_view(&s.st, P1).delayed.len(), 1);
    s.cast("Test Glade Imp").pay();
    s.pass_all();
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 41);
}

// Invariant 15: what stays blocked, by name.
#[test]
fn effect_trigger_shapes_left_blocked() {
    let boon = card(
        "Test Boon",
        "G",
        "Instant",
        "A:SP$ Effect | Boon$ True | Duration$ Permanent | Triggers$ SpellCast | SpellDescription$ Text.\n\
         SVar:SpellCast:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | TriggerZones$ Command | Execute$ TrigDraw | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw | Defined$ You | NumCards$ 1",
        "You get a boon with \"When you cast your next creature spell, draw a card.\"",
    );
    let b = forge_test_blockers(&boon);
    assert!(
        b.iter().any(|x| x == "Effect:Boon (triggers once)"),
        "{b:?}"
    );
    let next = card(
        "Test Long Watch",
        "G",
        "Instant",
        "A:SP$ Effect | Duration$ UntilTheEndOfYourNextTurn | Triggers$ SpellCast | SpellDescription$ Text.\n\
         SVar:SpellCast:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | TriggerZones$ Command | Execute$ TrigDraw | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw | Defined$ You | NumCards$ 1",
        "Until the end of your next turn, whenever you cast a creature spell, draw a card.",
    );
    assert!(forge_test_blockers(&next).is_empty());
    let all = next.replace(
        "ValidActivatingPlayer$ You",
        "ValidActivatingPlayer$ Player",
    );
    let b = forge_test_blockers(&all);
    assert!(
        b.iter().any(|x| x == "Effect:Triggers for this duration"),
        "{b:?}"
    );
}

// CR 603.7b–e, 514.2. The creator's spell is gone. Each later cast
// gets an independent choice, including casts on another player's turn.
const FLASH: &str = "Name:Test Violet Spark
ManaCost:0
Types:Instant
A:SP$ GainLife | Defined$ You | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Gain one life.";

#[test]
fn through_next_turn_gets_a_new_optional_target_on_every_cast() {
    let watch = card(
        "Test Long Ember",
        "0",
        "Sorcery",
        "A:SP$ Effect | Duration$ UntilTheEndOfYourNextTurn | Triggers$ Watch | SpellDescription$ Text.\n\
         SVar:Watch:Mode$ SpellCast | ValidActivatingPlayer$ You | Execute$ Ping | TriggerDescription$ Text.\n\
         SVar:Ping:DB$ DealDamage | DamageSource$ EffectSource | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | NumDmg$ 1",
        "The next few spells you cast spark an optional ping.",
    );
    let bear = card("Test Violet Bear", "0", "Creature Bear", "PT:2/3", "");
    let mut sc = scenario(&[&watch, FLASH, &bear]);
    let target = sc.card(P1, Zone::Battlefield, "Test Violet Bear");
    sc.card(P0, Zone::Hand, "Test Long Ember");
    sc.cards(P0, Zone::Hand, &["Test Violet Spark"; 4]);
    sc.card(P1, Zone::Hand, "Test Violet Spark");
    let mut s = Script::new(sc.build());
    s.cast("Test Long Ember").pass_all();
    assert_eq!(
        player_view(&s.st, P1).delayed[0].through_next_turn_of,
        Some(P0)
    );
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::DelayedCreated {
                through_next_turn_of: Some(P0),
                ..
            }
        )),
        1
    );
    s.cast("Test Violet Spark")
        .respond(Response::Pick(vec![]))
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(target).damage_marked, 0);
    main_phase_of(&mut s, P1);
    s.cast("Test Violet Spark").pass_all();
    assert!(s.st.stack.is_empty());
    s.pass()
        .cast("Test Violet Spark")
        .target_object(target)
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.object(target).damage_marked, 1);
    main_phase_of(&mut s, P0);
    s.cast("Test Violet Spark").target_object(target).pass_all();
    assert_eq!(s.st.object(target).damage_marked, 1);
    main_phase_of(&mut s, P1);
    assert!(s.st.delayed.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::DelayedEnded { .. })), 1);
    s.pass().cast("Test Violet Spark").pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(target).damage_marked, 0);
    let rules = text(&[&watch], "Test Long Ember");
    assert!(
        rules.starts_with("Until the end of your next turn, whenever you cast a spell"),
        "{rules}"
    );
}

const BEACON: &str = "Name:Test Beacon Bear
ManaCost:0
Types:Creature Bear
PT:2/3
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Beacon | TriggerDescription$ Text.
SVar:Beacon:DB$ Effect | Duration$ UntilTheEndOfYourNextTurn | Triggers$ Watch | EffectOwner$ TriggeredDefendingPlayer
SVar:Watch:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | Execute$ Cost | TriggerDescription$ Text.
SVar:Cost:DB$ Radiation | Defined$ You | Num$ 1
Oracle:On attack, the defender's spells add rad counters.";

#[test]
fn caster_and_end_of_duration_follow_the_defender_without_giving_them_control() {
    const RAD: card_model::CounterKind = card_model::CounterKind::RAD;
    use engine_core::OptionDesc;
    let defender = PlayerId(2);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BEACON, FLASH], &[]),
        17,
    );
    for p in [P0, P1, defender] {
        sc.library(p, "Forest", 20);
        sc.cards(p, Zone::Hand, &["Test Violet Spark"; 3]);
    }
    sc.turn(P0, Step::BeginningOfCombat);
    let attacker = sc.card(P0, Zone::Battlefield, "Test Beacon Bear");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        })
        .pass_all();
    assert_eq!(s.st.delayed[0].through_next_turn_of, Some(defender));
    main_phase_of(&mut s, P1);
    s.cast("Test Violet Spark").pass_all();
    assert!(s.st.stack.is_empty());
    s.pass().cast("Test Violet Spark");
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[1].controller, P0);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(defender).counters_of(RAD), 1);
    main_phase_of(&mut s, defender);
    s.cast("Test Violet Spark").pass_all().pass_all();
    assert_eq!(s.st.player(defender).counters_of(RAD), 2);
    assert_eq!(s.st.player(P0).counters_of(RAD), 0);
    main_phase_of(&mut s, P0);
    assert!(s.st.delayed.is_empty());
    let rules = text(&[BEACON], "Test Beacon Bear");
    assert!(
        rules.contains(
            "until the end of defending player's next turn, whenever that player casts a spell"
        ),
        "{rules}"
    );
    assert!(rules.contains("that player gets a rad counter"), "{rules}");
}

#[test]
fn defender_watch_rejects_partial_and_unrelated_effects() {
    for changed in [
        BEACON.replace("Defined$ You", "Defined$ Opponent"),
        BEACON.replace("Num$ 1", "Num$ X"),
        BEACON.replace("ValidCard$ Card |", "ValidCard$ Creature |"),
        BEACON.replace("UntilTheEndOfYourNextTurn", "Permanent"),
        BEACON.replace("DB$ Radiation", "DB$ Radiation | Condition$ Metalcraft"),
        BEACON.replace(
            "EffectOwner$ TriggeredDefendingPlayer",
            "EffectOwner$ Opponent",
        ),
    ] {
        assert!(!forge_test_blockers(&changed).is_empty(), "{changed}");
    }
}

// D-2551. The damage resolves before this trigger exists, but
// creatures with lethal damage die after it has started watching.
const CHORUS: &str = "Test Embers Chorus";
const DRUM: &str = "Test Embers Drum";
const LEAF: &str = "Test Embers Leaf";
const CUT: &str = "Test Embers Cut";
fn chorus() -> String {
    card(
        CHORUS,
        "0",
        "Sorcery",
        "A:SP$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Echo | SpellDescription$ Text.\n\
         SVar:Echo:DB$ DamageAll | DamageSource$ ParentTarget | ValidCards$ Creature.NotDefinedTargeted | NumDmg$ Strength | SubAbility$ Watch\n\
         SVar:Strength:ParentTargeted$CardPower\n\
         SVar:Watch:DB$ Effect | Triggers$ Fall\n\
         SVar:Fall:Mode$ ChangesZone | ValidCard$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Command | Execute$ Burn | TriggerDescription$ Text.\n\
         SVar:Burn:DB$ Dig | DigNum$ 1 | Defined$ You | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Allow\n\
         SVar:Allow:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Permission | Duration$ UntilTheEndOfYourNextTurn | ForgetOnMoved$ Exile | SubAbility$ End\n\
         SVar:Permission:Mode$ Continuous | MayPlay$ True | AffectedZone$ Exile | Affected$ Card.IsRemembered | Description$ Play it.\n\
         SVar:End:DB$ Cleanup | ClearRemembered$ True",
        "Target creature you control deals damage equal to its power to each other creature.",
    )
}

fn chorus_scene() -> Scenario {
    let mut sc = scenario(&[
        &chorus(),
        &elf(),
        &card(DRUM, "0", "Creature Wolf", "PT:3/5", ""),
        &card(LEAF, "0", "Creature Bird", "PT:1/1", ""),
        &card(
            CUT,
            "0",
            "Instant",
            "A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
            "Destroy target creature.",
        ),
    ]);
    sc.cards(P0, Zone::Hand, &[CHORUS, CUT]);
    sc.card(P0, Zone::Battlefield, DRUM);
    sc.card(P1, Zone::Battlefield, "Test Glade Imp");
    sc
}

#[test]
fn simultaneous_deaths_give_independent_plays_through_next_turn() {
    let mut sc = chorus_scene();
    sc.cards(P0, Zone::Battlefield, &["Test Glade Imp", "Test Glade Imp"]);
    sc.cards(P0, Zone::Library, &[LEAF, "Mountain"]);
    let mut s = Script::new(sc.build());
    let drum = s.find(P0, Zone::Battlefield, DRUM).unwrap();
    s.cast(CHORUS)
        .target_object(drum)
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(
        s.count(
            |e| matches!(e, Event::DamageDealt{source,amount:3,combat:false,..} if *source==drum)
        ),
        3
    );
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![1, 0]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    let mountain = s.find(P0, Zone::Exile, "Mountain").unwrap();
    let mut copy = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for s in [&mut s, &mut copy] {
        let land = |s: &Script| {
            s.has(|_, o| matches!(o,engine_core::OptionDesc::PlayLand{card} if *card==mountain))
        };
        assert!(!land(s));
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert!(land(s) && s.can_cast(LEAF));
        main_phase_of(s, P1);
        s.pass();
        assert!(!land(s) && !s.can_cast(LEAF));
        main_phase_of(s, P0);
        assert!(land(s) && s.can_cast(LEAF));
        s.cast(LEAF).pass_all().cast(CUT).target(LEAF).pass_all();
        assert!(
            s.st.stack.is_empty(),
            "the death watcher expired at cleanup"
        );
        main_phase_of(s, P1);
        main_phase_of(s, P0);
        assert!(!land(s));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn a_later_death_can_trigger_but_an_illegal_target_installs_nothing() {
    for illegal in [false, true] {
        let mut sc = chorus_scene();
        sc.card(P0, Zone::Library, LEAF);
        sc.card(P0, Zone::Hand, CUT);
        sc.card(P0, Zone::Battlefield, LEAF);
        let mut s = Script::new(sc.build());
        s.cast(CHORUS).target(DRUM);
        if illegal {
            s.cast(CUT).target(DRUM).pass_all().pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
            s.cast(CUT).target(LEAF).pass_all();
            assert!(s.st.stack.is_empty());
            assert!(s.find(P0, Zone::Exile, LEAF).is_none());
        } else {
            s.pass_all().pass_all();
            assert!(s.can_cast(LEAF));
            s.cast(CUT).target(DRUM).pass_all();
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert!(s.find(P0, Zone::Exile, "Forest").is_some());
        }
    }
}

#[test]
fn nested_exile_permission_needs_a_local_exile() {
    assert!(forge_test_blockers(&chorus()).is_empty());
    for (from, to) in [
        (" | RememberChanged$ True", ""),
        ("DestinationZone$ Exile", "DestinationZone$ Hand"),
        ("ForgetOnMoved$ Exile", "ForgetOnMoved$ Graveyard"),
        ("DigNum$ 1", "DigNum$ 2"),
        ("Affected$ Card.IsRemembered", "Affected$ Card"),
    ] {
        assert!(
            !forge_test_blockers(&chorus().replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

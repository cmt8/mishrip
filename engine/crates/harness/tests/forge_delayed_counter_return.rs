//! D-859. CR 400.7, 603.7c, 608.2h and 122.6.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId, Response, layers::controller_of, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tide Heron";
const HERON: &str = "Name:Test Tide Heron\nManaCost:0\nTypes:Creature Bird\nPT:2/2\n\
K:etbCounter:CHARGE:2:ValidCard$ Card.Self+wasCastByYou:Text.\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self+counters_GE1_CHARGE | TriggerZones$ Battlefield | Execute$ Wait | TriggerDescription$ Text.\n\
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | ValidPlayer$ Player | RememberObjects$ TriggeredNewCardLKICopy | Execute$ Again | TriggerDescription$ Text.\n\
SVar:Again:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Defined$ DelayTriggerRememberedLKI | GainControl$ True | WithCountersType$ CHARGE | WithCountersAmount$ N\n\
SVar:N:Spawner>TriggeredCard$CardCounters.CHARGE/Minus.1\nOracle:If you cast this creature, it enters with two charge counters. When it dies with a charge counter, return it to the battlefield with one fewer charge counter on it at the beginning of the next end step.";
const KILL: &str = "Name:Test Tide Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Tide Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | LoseControl$ EOT | Untap$ True | AddKWs$ Haste | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Tide Call\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Tide Twin\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";
const DOUBLE: &str = "Name:Test Tide Season\nManaCost:2\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HERON, KILL, TAKE, RETURN, COPY, DOUBLE], &[]),
        859,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.cards(A, Hand, &["Test Tide Cut"; 3]);
    sc
}
fn kill(s: &mut Script, id: ObjectId) {
    s.cast("Test Tide Cut").target_object(id).pass_all();
}
fn end(s: &mut Script, p: PlayerId) {
    for _ in 0..60 {
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.step == Step::End && s.st.turn.active == p => return,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("missing end step");
}
#[test]
fn a_new_end_step_is_needed_each_time_and_the_last_counter_still_returns_the_card() {
    let mut sc = setup();
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    for part in [
        "if you cast it",
        "one fewer charge counter",
        "the next end step",
    ] {
        assert!(text.contains(part), "{text}");
    }
    assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), 2);
    kill(&mut s, id);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].facts.amount, 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut replay] {
        end(g, A);
        assert!(g.st.delayed.is_empty());
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        let fresh = g.find(A, Battlefield, NAME).unwrap();
        assert_ne!(id, fresh);
        assert_eq!(g.st.object(fresh).counters_of(CounterKind::CHARGE), 1);
        kill(g, fresh);
        g.pass_all();
        assert_eq!(g.st.delayed.len(), 1);
        assert_eq!(g.st.delayed[0].facts.amount, 0);
        end(g, B);
        g.pass_all();
        let last = g.find(A, Battlefield, NAME).unwrap();
        assert_eq!(g.st.object(last).counters_of(CounterKind::CHARGE), 0);
        g.pass();
        kill(g, last);
        assert!(g.st.stack.is_empty() && g.st.delayed.is_empty());
        assert!(g.find(A, Graveyard, NAME).is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(&s.events[mark..], replay.events);
}
#[test]
fn the_last_controller_returns_it_and_entry_counter_modifiers_apply_to_the_new_amount() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Tide Season");
    sc.card(A, Hand, "Test Tide Loan");
    let id = sc.card(B, Battlefield, NAME);
    sc.counters(id, CounterKind::CHARGE, 3);
    sc.counters(id, CounterKind::PlusOne, 2);
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Loan").target_object(id).pass_all();
    kill(&mut s, id);
    s.pass_all();
    assert_eq!(s.st.delayed[0].controller, A);
    assert_eq!(s.st.delayed[0].facts.amount, 2);
    end(&mut s, A);
    s.pass_all();
    let fresh = s.find(B, Battlefield, NAME).unwrap();
    assert_eq!(controller_of(&s.st, fresh), A);
    assert_eq!(s.st.object(fresh).counters_of(CounterKind::CHARGE), 4);
    assert_eq!(s.st.object(fresh).counters_of(CounterKind::PlusOne), 0);
}
#[test]
fn a_returned_and_killed_card_is_not_the_object_the_delay_remembers() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Tide Call");
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::CHARGE, 4);
    let mut s = Script::new(sc.build());
    kill(&mut s, id);
    s.pass_all();
    let grave = s.find(A, Graveyard, NAME).unwrap();
    s.cast("Test Tide Call").target_object(grave).pass_all();
    let fresh = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(fresh).counters_of(CounterKind::CHARGE), 0);
    kill(&mut s, fresh);
    assert!(s.st.stack.is_empty());
    end(&mut s, A);
    s.pass_all();
    assert!(s.find(A, Battlefield, NAME).is_none());
    assert_ne!(s.find(A, Graveyard, NAME).unwrap(), grave);
}
#[test]
fn casting_from_the_command_zone_counts_but_copying_the_spell_does_not() {
    let mut sc = setup();
    sc.commander(A, Command, NAME);
    sc.card(A, Hand, "Test Tide Twin");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    let spell = s.st.stack[0].id;
    s.cast("Test Tide Twin")
        .target_object(spell)
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 2);
    for &id in &s.st.zones.battlefield {
        let obj = s.st.object(id);
        assert_eq!(
            obj.counters_of(CounterKind::CHARGE),
            if obj.is_token { 0 } else { 2 }
        );
    }
}
#[test]
fn reject_mismatched_delayed_amounts_conditions_and_destinations() {
    for bad in [
        HERON.replace("wasCastByYou", "wasCastByOpponent"),
        HERON.replace("counters_GE1_CHARGE", "counters_EQ0_CHARGE"),
        HERON.replace("counters_GE1_CHARGE", "counters_GE1_P1P1"),
        HERON.replace("CardCounters.CHARGE", "CardCounters.P1P1"),
        HERON.replace("Minus.1", "Plus.1"),
        HERON.replace("GainControl$ True", "GainControl$ False"),
        HERON.replace(
            "battlefield with one fewer",
            "battlefield under its owner's control with one fewer",
        ),
        HERON.replace("ValidPlayer$ Player", "ValidPlayer$ You"),
        HERON.replace("Destination$ Battlefield", "Destination$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1345. Continuous effects applied to a delayed return.
const PIT: &str = "Name:Test Midnight Tide\nManaCost:4\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouDontCtrl | TriggerZones$ Battlefield | Execute$ Wait | TriggerDescription$ Text.\n\
 SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Rise | RememberObjects$ TriggeredNewCardLKICopy | TriggerDescription$ Text.\n\
 SVar:Rise:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | WithCountersType$ P1P1 | StaticEffect$ Changed\n\
 SVar:Changed:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Zombie | AddColor$ Black\nOracle:At the next end step return that card to the battlefield under your control with a +1/+1 counter on it as a black Zombie in addition to its other colors and types.";
const FISH: &str = "Name:Test Tide Fish\nManaCost:U\nTypes:Creature Fish\nPT:1/2\nOracle:";
const LOOK: &str = "Name:Test Tide Dock\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Zombie+YouCtrl | TriggerZones$ Battlefield | Execute$ Life | TriggerDescription$ Text.\n\
 SVar:Life:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const BURN: &str = "Name:Test Tide Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Tide Out\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn midnight(owner: PlayerId) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PIT, FISH, LOOK, BURN, OUT, DOUBLE, KILL], &[]),
        1345,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PostcombatMain);
    let pit = sc.card(A, Battlefield, "Test Midnight Tide");
    let fish = sc.card(owner, Battlefield, "Test Tide Fish");
    sc.cards(A, Battlefield, &["Test Tide Season", "Test Tide Dock"]);
    sc.cards(
        A,
        Hand,
        &["Test Tide Cut", "Test Tide Break", "Test Tide Out"],
    );
    (Script::new(sc.build()), pit, fish)
}
#[test]
fn delayed_entry_has_its_new_color_type_controller_and_replaced_counters_together() {
    let (mut s, pit, fish) = midnight(B);
    let text = rules_text(s.st.card_def(pit)).join(" ");
    for word in [
        "end step",
        "black",
        "Zombie",
        "+1/+1 counter",
        "your control",
    ] {
        assert!(text.contains(word), "{word}: {text}");
    }
    kill(&mut s, fish);
    s.cast("Test Tide Break")
        .target_object(pit)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        end(game, A);
        game.pass_all();
        let fresh = game.find(B, Battlefield, "Test Tide Fish").unwrap();
        let c = engine_core::layers::chars(&game.st, fresh);
        assert_eq!(c.controller, A);
        assert!(c.has_subtype("Fish") && c.has_subtype("Zombie"));
        assert!(
            c.colors.contains(&card_model::Color::Blue)
                && c.colors.contains(&card_model::Color::Black)
        );
        assert_eq!(game.st.object(fresh).counters_of(CounterKind::PlusOne), 2);
        assert_eq!(game.st.stack.len(), 1);
        game.pass_all();
        assert_eq!(game.st.player(A).life, 41);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn no_return_for_a_friendly_creature_or_a_card_that_left_the_graveyard() {
    for owner in [A, B] {
        let (mut s, _, fish) = midnight(owner);
        kill(&mut s, fish);
        if owner == B {
            s.pass_all();
            assert_eq!(s.st.delayed.len(), 1);
            end(&mut s, A);
            let card = s.find(B, Graveyard, "Test Tide Fish").unwrap();
            s.cast("Test Tide Out")
                .target_object(card)
                .pass_all()
                .pass_all();
            assert!(s.find(B, Exile, "Test Tide Fish").is_some());
        } else {
            assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
        }
        assert!(s.find(owner, Battlefield, "Test Tide Fish").is_none());
    }
}
#[test]
fn reject_unsupported_entry_scope_or_duration() {
    for (from, to) in [
        ("Card.IsRemembered", "Creature.YouCtrl"),
        (
            "AddColor$ Black",
            "AddColor$ Black | Duration$ UntilEndOfTurn",
        ),
        ("AddType$ Zombie", "AddType$ UnknownType"),
    ] {
        assert!(
            !forge_test_blockers(&PIT.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

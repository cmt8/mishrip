//! D-1030. See docs/rules-notes/d1030-phase-until.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId,
    actions::{GameAction, execute},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BAT: &str = "Name:Test Swift Bat\nManaCost:0\nTypes:Creature Bat\nPT:2/3\nOracle:";
const PIN: &str =
    "Name:Test Curling Pin\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Text.";
const DROP: &str = "Name:Test Noon Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Noon Sweep\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const HIDE: &str = "Name:Test Noon Haze\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const LOCK:&str="Name:Test Frost Circle
ManaCost:0
Types:Enchantment
T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Origin$ Any | Execute$ Away | TriggerDescription$ Text.
SVar:Away:DB$ Phases | ValidTgts$ Creature | ConditionPresent$ Card.Self | WontPhaseInNormal$ True | SubAbility$ Wait";
const MASS:&str="Name:Test Stillness
ManaCost:0
Types:Enchantment
K:Vanishing
T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Origin$ Any | Execute$ Rise | TriggerDescription$ Text.
SVar:Rise:DB$ UntapAll | ValidCards$ Creature | SubAbility$ Away
SVar:Away:DB$ Phases | AllValid$ Creature | ConditionPresent$ Card.Self | WontPhaseInNormal$ True | RememberAffected$ True | SubAbility$ Wait
SVar:Payoff:DB$ PutCounter | CounterNum$ N | CounterType$ TIME | SubAbility$ Done
SVar:N:Count$RememberedSize
SVar:Done:DB$ Cleanup | ClearRemembered$ True";
const LAMP:&str="Name:Test Prism Lamp
ManaCost:1
Types:Artifact
A:AB$ Untap | Cost$ T | ValidTgts$ Creature.YouCtrl | SubAbility$ Away | SpellDescription$ Text.
SVar:Away:DB$ Phases | Defined$ Targeted | ConditionPresent$ Card.Self | WontPhaseInNormal$ True | RememberAffected$ True | SubAbility$ Wait";
fn link(first: &str, remembered: &str, tap: bool, payoff: bool) -> String {
    let tap = if tap { " | Tapped$ True" } else { "" };
    let then = if payoff { " | SubAbility$ Payoff" } else { "" };
    format!("{first}
SVar:Wait:DB$ Effect | RememberObjects$ {remembered} | Triggers$ Gone | ImprintCards$ Self | ConditionPresent$ Card.Self | Duration$ Permanent | ForgetOnPhasedIn$ True{then}
SVar:Gone:Mode$ ChangesZone | ValidCard$ Card.IsImprinted | Origin$ Battlefield | Destination$ Any | Execute$ Back | TriggerZones$ Command | TriggerController$ TriggeredCardController | Static$ True | TriggerDescription$ Text.
SVar:Back:DB$ Phases | PhaseInOrOut$ True | Defined$ Remembered{tap} | SubAbility$ Clear
SVar:Clear:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile
Oracle:Untap target creature you control.")
}
const TWICE:&str="Name:Test Twin Bell
ManaCost:0
Types:Artifact
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Double | Description$ Text.
SVar:Double:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice
Oracle:Text.";
const CIRCLE: &str = "Test Frost Circle";
const STILL: &str = "Test Stillness";
const F: &str = "Test Swift Bat";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                &link(LOCK, "Targeted", true, false),
                &link(MASS, "Remembered", false, true),
                &link(LAMP, "Remembered", false, false),
                &link(
                    &MASS
                        .replace("Test Stillness", "Test Tide Giant")
                        .replace("Types:Enchantment", "Types:Creature Giant\nPT:5/5"),
                    "Remembered",
                    false,
                    true,
                ),
                "Name:Test Broken Bell\nManaCost:4\nTypes:Artifact\nA:AB$ DestroyAll | Cost$ T | ValidCards$ Permanent.nonLand+cmcLEX | SorcerySpeed$ True | SubAbility$ Shatter | SpellDescription$ Text.\nSVar:Shatter:DB$ Sacrifice | ConditionDefined$ Self\nSVar:X:Count$CardCounters.TIME\nOracle:Text.",
                TWICE,
                BAT,
                PIN,
                DROP,
                SWEEP,
                HIDE,
            ],
            &[],
        ),
        1030,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[CIRCLE, "Test Noon Recall", "Test Noon Haze"]);
    sc
}
fn next_upkeep(s: &mut Script, p: PlayerId) {
    for _ in 0..32 {
        if s.st.turn.active == p && s.st.turn.step == Step::Upkeep {
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    panic!("never reached upkeep");
}
fn circle(s: &mut Script, bat: ObjectId) -> ObjectId {
    s.cast(CIRCLE).pass_all().target_object(bat);
    s.find(A, Battlefield, CIRCLE).unwrap()
}
#[test]
fn suppress_the_untap_return_and_keep_attachments_counters_and_identity() {
    let mut sc = scene();
    let bat = sc.card(B, Battlefield, F);
    sc.counters(bat, CounterKind::PlusOne, 2);
    let pin = sc.card(A, Battlefield, "Test Curling Pin");
    sc.attach(pin, bat);
    let mut s = Script::new(sc.build());
    let source = circle(&mut s, bat);
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("phases out until") && text.contains("Tap it"),
        "{text}"
    );
    s.pass_all();
    let v = player_view(&s.st, B);
    assert_eq!(v.phased_out.len(), 2);
    assert_eq!(
        v.phased_out
            .iter()
            .find(|o| o.id == bat)
            .unwrap()
            .phased_until
            .unwrap()
            .source,
        source
    );
    assert!(harness::text::board(&v).contains("phased out until Test Frost Circle leaves"));
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    next_upkeep(&mut s, B);
    assert!(s.st.zones.phased_out.contains(&bat));
    assert!(s.st.object(pin).phased.unwrap().indirectly);
    s.pass()
        .cast("Test Noon Recall")
        .target_object(source)
        .pass_all();
    assert!(s.st.stack.is_empty() && s.st.zones.phased_out.is_empty());
    assert!(s.st.object(bat).tapped);
    assert_eq!(s.st.object(bat).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.st.object(pin).attached_to, Some(bat));
    assert!(!s.st.object(pin).tapped);
    assert_eq!(
        s.count(|e| matches!(e,Event::ZoneChange{old,..}if *old==bat || *old==pin)),
        0
    );
}
#[test]
fn an_earlier_phase_in_cancels_the_link_even_after_phasing_out_again() {
    let mut sc = scene();
    let bat = sc.card(B, Battlefield, F);
    let mut s = Script::new(sc.build());
    let source = circle(&mut s, bat);
    s.pass_all();
    execute(&mut s.st, GameAction::PhaseIn { objects: vec![bat] });
    assert!(!s.st.object(bat).tapped);
    s.cast("Test Noon Haze").target_object(bat).pass_all();
    s.cast("Test Noon Recall").target_object(source).pass_all();
    assert!(s.st.zones.phased_out.contains(&bat));
    next_upkeep(&mut s, B);
    assert!(s.st.zones.battlefield.contains(&bat));
    assert!(!s.st.object(bat).tapped);
}
#[test]
fn departed_target_fizzles_and_departed_source_cannot_hide_the_target() {
    for target in [false, true] {
        let mut sc = scene();
        let bat = sc.card(B, Battlefield, F);
        let mut s = Script::new(sc.build());
        let source = circle(&mut s, bat);
        s.cast("Test Noon Recall")
            .target_object(if target { bat } else { source })
            .pass_all()
            .pass_all();
        assert!(s.st.zones.phased_out.is_empty());
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(target)
        );
    }
}
#[test]
fn phasing_the_source_does_not_end_or_prevent_the_return_link() {
    for before in [true, false] {
        let mut sc = scene();
        let bat = sc.card(B, Battlefield, F);
        let mut s = Script::new(sc.build());
        let source = circle(&mut s, bat);
        if !before {
            s.pass_all();
        }
        s.cast("Test Noon Haze").target_object(source).pass_all();
        if before {
            s.pass_all();
        }
        assert_eq!(s.st.zones.phased_out.len(), 2);
        next_upkeep(&mut s, B);
        next_upkeep(&mut s, A);
        assert_eq!(s.st.zones.phased_out, vec![bat]);
        s.cast("Test Noon Recall").target_object(source).pass_all();
        assert!(s.st.object(bat).tapped && s.st.zones.phased_out.is_empty());
    }
}
#[test]
fn simultaneous_source_departures_return_everyone_in_one_event_without_retapping() {
    let mut sc = scene();
    sc.cards(A, Hand, &[CIRCLE, "Test Noon Sweep"]);
    let a = sc.card(A, Battlefield, F);
    let b = sc.card(B, Battlefield, F);
    sc.tapped(b);
    let mut s = Script::new(sc.build());
    for bat in [a, b] {
        s.cast(CIRCLE).pass_all().target_object(bat).pass_all();
    }
    s.cast("Test Noon Sweep").pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::PhasedIn{objects}if objects==&[a,b])),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Tapped { .. })), 1);
    assert!(s.st.object(a).tapped && s.st.object(b).tapped);
}
#[test]
fn untap_the_original_set_even_if_source_left_and_count_only_creatures() {
    for left in [true, false] {
        let mut sc = scene();
        sc.card(A, Hand, STILL);
        let a = sc.card(A, Battlefield, F);
        let b = sc.card(B, Battlefield, F);
        sc.tapped(a);
        sc.tapped(b);
        sc.counters(b, CounterKind::STUN, 1);
        let pin = sc.card(A, Battlefield, "Test Curling Pin");
        sc.attach(pin, b);
        let mut s = Script::new(sc.build());
        s.cast(STILL).pass_all();
        let source = s.find(A, Battlefield, STILL).unwrap();
        if left {
            s.cast("Test Noon Recall").target_object(source).pass_all();
        }
        s.pass_all();
        assert!(!s.st.object(a).tapped);
        assert!(s.st.object(b).tapped);
        assert_eq!(s.st.object(b).counters_of(CounterKind::STUN), 0);
        if left {
            assert!(s.st.zones.phased_out.is_empty());
            continue;
        }
        assert_eq!(s.st.zones.phased_out.len(), 3);
        assert_eq!(s.st.object(source).counters_of(CounterKind::TIME), 2);
        s.cast("Test Noon Recall").target_object(source).pass_all();
        assert!(s.st.zones.phased_out.is_empty());
        assert!(!s.st.object(a).tapped);
        assert!(s.st.object(b).tapped);
    }
}
#[test]
fn an_activated_untap_uses_the_same_target_and_never_taps_it_on_return() {
    let mut sc = scene();
    let lamp = sc.card(A, Battlefield, "Test Prism Lamp");
    let bat = sc.card(A, Battlefield, F);
    sc.tapped(bat);
    let mut s = Script::new(sc.build());
    s.activate("Test Prism Lamp")
        .target_object(bat)
        .pay()
        .pass_all();
    assert_eq!(s.st.zones.phased_out, vec![bat]);
    s.cast("Test Noon Recall").target_object(lamp).pass_all();
    assert!(!s.st.object(bat).tapped);
}
#[test]
fn the_source_can_phase_itself_out_keeping_everyone_out_indefinitely() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Tide Giant");
    let bat = sc.card(B, Battlefield, F);
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Giant").pass_all();
    let source = s.find(A, Battlefield, "Test Tide Giant").unwrap();
    s.pass_all();
    next_upkeep(&mut s, B);
    next_upkeep(&mut s, A);
    assert!(s.st.zones.phased_out.contains(&source) && s.st.zones.phased_out.contains(&bat));
    assert_eq!(s.st.object(source).counters_of(CounterKind::TIME), 0);
}

#[test]
fn the_count_can_be_replaced_and_vanishing_returns_the_creature() {
    for double in [false, true] {
        let mut sc = scene();
        if double {
            sc.card(A, Battlefield, "Test Twin Bell");
        }
        sc.card(A, Hand, STILL);
        let bat = sc.card(B, Battlefield, F);
        let mut s = Script::new(sc.build());
        s.cast(STILL).pass_all().pass_all();
        let source = s.find(A, Battlefield, STILL).unwrap();
        assert_eq!(
            s.st.object(source).counters_of(CounterKind::TIME),
            if double { 2 } else { 1 }
        );
        next_upkeep(&mut s, A);
        s.pass_all();
        if double {
            assert_eq!(s.st.object(source).counters_of(CounterKind::TIME), 1);
            assert!(s.st.zones.phased_out.contains(&bat));
        } else {
            s.pass_all();
            assert!(s.find(A, Graveyard, STILL).is_some());
            assert!(s.st.zones.battlefield.contains(&bat));
        }
    }
}

#[test]
fn a_bare_self_qualifier_still_sacrifices_the_source_after_destruction() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Broken Bell");
    sc.card(B, Battlefield, F);
    let mut s = Script::new(sc.build());
    s.activate("Test Broken Bell").pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Broken Bell").is_some());
    assert!(s.find(B, Graveyard, F).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
}

#[test]
fn incomplete_links_extra_timing_and_mismatched_groups_stay_blocked() {
    let lock = link(LOCK, "Targeted", true, false);
    for bad in [
        lock.replace("ForgetOnPhasedIn$ True", "ForgetOnPhasedIn$ False"),
        lock.replace("Static$ True", "Static$ False"),
        lock.replace("Tapped$ True", "Tapped$ False"),
        lock.replace("Card.IsImprinted", "Creature"),
        lock.replace("Destination$ Exile", "Destination$ Hand"),
        link(MASS, "Remembered", false, true).replace("AllValid$ Creature", "AllValid$ Artifact"),
        link(MASS, "Remembered", false, true)
            .replace("Count$RememberedSize", "Count$Valid Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_tap_on_return_belongs_to_the_original_instruction_even_if_the_source_changed_hands() {
    let watch = "Name:Test Winter Gate
ManaCost:2
Types:Enchantment
T:Mode$ Taps | ValidCard$ Creature.OppCtrl | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ See | TriggerDescription$ Text.
SVar:See:DB$ GainLife | LifeAmount$ 1
Oracle:Text.";
    let take = "Name:Test Noon Theft
ManaCost:0
Types:Instant
A:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.
Oracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[&link(LOCK, "Targeted", true, false), BAT, DROP, watch, take],
            &[],
        ),
        2351,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Winter Gate");
    let bat = sc.card(B, Battlefield, F);
    sc.cards(A, Hand, &[CIRCLE, "Test Noon Recall"]);
    sc.card(B, Hand, "Test Noon Theft");
    let mut s = Script::new(sc.build());
    let source = circle(&mut s, bat);
    s.pass_all()
        .pass()
        .cast("Test Noon Theft")
        .target_object(source)
        .pass_all();
    assert!(s.st.zones.phased_out.contains(&bat));
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.cast("Test Noon Recall").target_object(source).pass_all();
    assert!(s.st.object(bat).tapped);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}

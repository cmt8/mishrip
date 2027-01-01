//! D-1439. See docs/rules-notes/d1439-copy-controlled.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH:&str="Name:Test Prism Keeper
ManaCost:CW CU CB CR CG
Types:Creature Elf
PT:3/4
K:Devoid
T:Mode$ SpellCast | ValidCard$ Card.Elf | ValidActivatingPlayer$ You | Execute$ Echo | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Echo:AB$ CopySpellAbility | Cost$ C | Defined$ ValidStack Spell.YouCtrl | MayChooseTarget$ True | IgnoreFreeze$ True | SubAbility$ More
SVar:More:DB$ CopySpellAbility | Defined$ ValidStack Ability.YouCtrl+otherAbility | MayChooseTarget$ True | IgnoreFreeze$ True
Oracle:Devoid\\nYou may pay {C} to copy spells and abilities. You may choose new targets for the copies.";
const QUARRY: &str = "Name:Test Quarry\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const ELF: &str =
    "Name:Test Hasty Elf\nManaCost:0\nTypes:Creature Elf\nPT:1/2\nK:Flash\nOracle:Flash";
const BELL: &str = "Name:Test Bell\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | ValidTgts$ Player | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const DRUM: &str = "Name:Test Drum\nManaCost:1\nTypes:Artifact\nA:AB$ Counter | Cost$ T | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const PULSE: &str = "Name:Test Pulse\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const ODD: &str = "Name:Test Solo\nManaCost:0\nTypes:Instant\nS:Mode$ CantBeCopied | ValidCard$ Card.Self | EffectZone$ Stack | Description$ Text.\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const MORE:&str="Name:Test Lens
ManaCost:1
Types:Artifact
R:Event$ CopySpell | ValidPlayer$ You | ActiveZones$ Battlefield | ValidSpell$ Spell | ReplaceWith$ Extra | Description$ Text.
SVar:Extra:DB$ ReplaceEffect | VarName$ Amount | VarValue$ Plus
SVar:Plus:ReplaceCount$Amount/Plus.1
Oracle:If you would copy a spell one or more times, instead copy it that many times plus an additional time. You may choose new targets for the additional copy.";

fn setup_land(available: bool) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[WATCH, ELF, QUARRY, BELL, DRUM, PULSE, STOP, ODD, MORE],
            &[],
        ),
        1439,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(
        A,
        Battlefield,
        &["Test Prism Keeper", "Test Bell", "Test Drum"],
    );
    if available {
        sc.card(A, Battlefield, "Test Quarry");
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Hasty Elf",
            "Test Hasty Elf",
            "Test Solo",
            "Test Stop",
            "Test Pulse",
        ],
    );
    sc.card(B, Hand, "Test Pulse");
    sc
}
fn pay(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("accept", |_, o| *o == OptionDesc::Accept).pay();
}
fn copies(s: &Script) -> Vec<ObjectId> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::CopiedOnStack {
                original,
                controller: A,
                ..
            } => Some(*original),
            _ => None,
        })
        .collect()
}
#[test]
fn cr_405_3_order_each_group_and_retarget_later_copies_to_earlier_copies() {
    let mut s = Script::new(setup_land(true).build());
    let text =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Prism Keeper").unwrap())).join(" ");
    assert!(
        text.contains("copy all spells")
            && text.contains("other activated and triggered abilities"),
        "{text}"
    );
    s.activate("Test Bell").target_player(A).pay();
    s.cast("Test Pulse").target_player(B);
    let pulse = s.st.stack[1].id;
    s.activate("Test Drum").target_object(pulse).pay();
    s.cast("Test Stop")
        .target_object(pulse)
        .cast("Test Hasty Elf");
    let ids: Vec<_> = s.st.stack.iter().map(|o| o.id).collect();
    assert_eq!(ids.len(), 6);
    s.pass_all();
    pay(&mut s);
    assert_eq!(s.kind(), ChoiceKind::OrderStackCopies);
    assert_eq!(
        s.options(),
        [1, 3, 4].map(|i| OptionDesc::Card { card: ids[i] })
    );
    assert!(player_view(&s.st, B).decision.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Order(vec![2, 0, 1])).target_player(A);
        let pulse_copy = g.st.stack[7].id;
        let stop_copy = g.st.stack[8].id;
        assert!(!g.options().contains(&OptionDesc::Target {
            target: Target::Object(stop_copy)
        }));
        g.target_object(pulse_copy);
        assert_eq!(g.kind(), ChoiceKind::OrderStackCopies);
        assert_eq!(
            g.options(),
            [0, 2].map(|i| OptionDesc::Card { card: ids[i] })
        );
        let v = player_view(&g.st, A);
        assert!(harness::text::option_line(&v, &g.options()[0]).contains("stack #"));
        g.respond(Response::Order(vec![1, 0]));
        g.st = load_json(&save_json(&g.st)).unwrap();
        g.target_object(stop_copy).target_player(B);
        assert_eq!(copies(g), [4, 1, 3, 2, 0].map(|i| ids[i]));
        assert_eq!(g.st.stack.len(), 10);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(B).life, 44);
        assert!(g.st.stack_object(stop_copy).is_none());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 37);
        g.pass_all();
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.st.object(id).is_token)
                .count(),
            1
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_707_10_a_previous_instance_of_the_same_trigger_is_copied() {
    let mut sc = setup_land(true);
    sc.card(A, Battlefield, "Test Quarry");
    let mut s = Script::new(sc.build());
    s.cast("Test Hasty Elf").cast("Test Hasty Elf");
    let ids: Vec<_> = s.st.stack.iter().map(|o| o.id).collect();
    s.pass_all();
    pay(&mut s);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(copies(&s), [ids[0], ids[2], ids[1]]);
    assert_eq!(s.st.stack.len(), 6);
    assert!(s.st.stack.last().unwrap().is_ability());
    // The copied trigger still asks for payment if possible.
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.stack.len(), 5);
}
#[test]
fn cr_608_2h_only_current_copyable_objects_you_control() {
    let mut s = Script::new(setup_land(true).build());
    s.cast("Test Solo")
        .pass()
        .cast("Test Pulse")
        .target_player(A)
        .pass()
        .cast("Test Hasty Elf");
    let elf = s.st.stack[2].id;
    s.cast("Test Stop").target_object(elf).pass_all().pass_all();
    pay(&mut s);
    assert!(copies(&s).is_empty());
    assert_eq!(s.st.stack.len(), 2);
}
#[test]
fn cr_614_5_additional_copies_are_ordered_per_spell() {
    let mut sc = setup_land(true);
    sc.card(A, Battlefield, "Test Lens");
    let mut s = Script::new(sc.build());
    s.cast("Test Pulse").target_player(B).cast("Test Hasty Elf");
    let ids: Vec<_> = s.st.stack.iter().map(|o| o.id).collect();
    s.pass_all();
    pay(&mut s);
    assert_eq!(s.options().len(), 4);
    s.respond(Response::Order(vec![0, 2, 1, 3]))
        .target_player(B)
        .target_player(A);
    assert_eq!(copies(&s), [ids[0], ids[1], ids[0], ids[1]]);
}
#[test]
fn declining_or_lacking_colorless_mana_makes_neither_group() {
    for available in [true, false] {
        let mut sc = setup_land(available);
        sc.card(A, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        s.activate("Test Bell")
            .target_player(A)
            .pay()
            .cast("Test Hasty Elf")
            .pass_all();
        if available {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert!(copies(&s).is_empty());
        assert_eq!(s.st.stack.len(), 2);
    }
}
#[test]
fn casting_the_source_does_not_trigger_itself() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, QUARRY], &[]),
        1439,
    );
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Test Quarry"; 6]);
    sc.card(A, Hand, "Test Prism Keeper");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Keeper").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Battlefield, "Test Prism Keeper").is_some());
}

#[test]
fn unsupported_stack_filters_fail_closed() {
    for bad in [
        WATCH.replace("+otherAbility", ""),
        WATCH.replace("IgnoreFreeze$ True", "IgnoreFreeze$ False"),
        WATCH.replace("Spell.YouCtrl", "Spell.OppCtrl"),
        WATCH.replace("MayChooseTarget$ True", "MayChooseTarget$ True | Amount$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1522. Target selection and copy order are independent choices.
const ECHO_WAVE: &str = "Name:Test Echo Wave\nManaCost:0\nTypes:Instant\n\
    S:Mode$ CantBeCopied | ValidCard$ Card.Self | EffectZone$ Stack | Description$ Text.\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetMin$ 0 | TargetMax$ X | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\n\
    SVar:X:Count$ValidStack Card\nOracle:This spell can't be copied.\\nCopy any number of target instant and/or sorcery spells. You may choose new targets for the copies.";
const TIDAL: &str = "Name:Test Rising Tide\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";

fn wave(more: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ECHO_WAVE, PULSE, ODD, STOP, ELF, BELL, TIDAL, MORE], &[]),
        1522,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 6);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Echo Wave",
            "Test Echo Wave",
            "Test Pulse",
            "Test Solo",
            "Test Stop",
            "Test Rising Tide",
            "Test Hasty Elf",
        ],
    );
    sc.card(B, Hand, "Test Pulse");
    sc.card(A, Battlefield, "Test Bell");
    if more {
        sc.card(A, Battlefield, "Test Lens");
    }
    Script::new(sc.build())
}
fn select_wave(s: &mut Script, chosen: &[ObjectId]) {
    let picks = chosen
        .iter()
        .map(|&id| {
            s.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Object(id),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(picks)).pay();
}
#[test]
fn cr_405_3_choose_the_order_after_removing_illegal_and_uncopyable_spells() {
    let mut s = wave(false);
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Echo Wave").unwrap())).join(" ");
    assert!(
        text.contains("any number of target instant and/or sorcery spells"),
        "{text}"
    );
    s.cast("Test Rising Tide")
        .cast("Test Hasty Elf")
        .activate("Test Bell")
        .target_player(A)
        .pay()
        .cast("Test Pulse")
        .target_player(A)
        .cast("Test Solo")
        .pass()
        .cast("Test Pulse")
        .target_player(B)
        .pass();
    let ids: Vec<_> = s.st.stack.iter().map(|o| o.id).collect();
    assert_eq!(ids.len(), 6);
    s.cast("Test Echo Wave");
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 0, max: 4 }
    );
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 0])).is_err());
    assert_eq!(hash, s.st.state_hash());
    select_wave(&mut s, &[ids[0], ids[3], ids[4], ids[5]]);
    s.cast("Test Stop")
        .target_object(ids[3])
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderStackCopies);
    assert_eq!(
        s.options(),
        [ids[0], ids[5]].map(|card| OptionDesc::Card { card })
    );
    let mut r = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut r] {
        g.respond(Response::Order(vec![1, 0])).target_player(A);
        assert_eq!(copies(g), [ids[5], ids[0]]);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 41);
        assert_eq!(g.st.player(B).life, 40);
    }
    assert_eq!(s.st.state_hash(), r.st.state_hash());
}
#[test]
fn cr_707_10_zero_spells_omitted_spells_and_an_uncopyable_wave() {
    let mut s = wave(false);
    s.cast("Test Echo Wave");
    if matches!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 }) {
        select_wave(&mut s, &[]);
    }
    s.cast("Test Pulse").target_player(A);
    let first = s.st.stack[0].id;
    s.cast("Test Echo Wave");
    select_wave(&mut s, &[first]);
    s.pass_all();
    assert!(copies(&s).is_empty());
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn cr_614_5_additional_copies_can_be_interleaved_across_the_selected_spells() {
    let mut s = wave(true);
    s.cast("Test Rising Tide")
        .cast("Test Pulse")
        .target_player(A);
    let ids: Vec<_> = s.st.stack.iter().map(|o| o.id).collect();
    s.cast("Test Echo Wave");
    select_wave(&mut s, &ids);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderStackCopies);
    s.respond(Response::Order(vec![0, 2, 1, 3]))
        .target_player(B)
        .target_player(A);
    assert_eq!(copies(&s), [ids[0], ids[1], ids[0], ids[1]]);
}
#[test]
fn restricted_stack_copy_groups_stay_blocked() {
    assert!(forge_test_blockers(ECHO_WAVE).is_empty());
    for bad in [
        ECHO_WAVE.replace("TargetMin$ 0", "TargetMin$ 1"),
        ECHO_WAVE.replace("ValidStack Card", "ValidStack Sorcery"),
        ECHO_WAVE.replace("Instant,Sorcery", "Card"),
        ECHO_WAVE.replace("MayChooseTarget$ True", "MayChooseTarget$ False"),
        ECHO_WAVE.replace("MayChooseTarget$ True", "MayChooseTarget$ True | Amount$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

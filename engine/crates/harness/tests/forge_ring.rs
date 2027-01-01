//! D-475, D-476. Invented cards exercising the four abilities of the Ring.
use card_model::{Keyword, Supertype};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    layers::chars, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const INVITE: &str = "Name:Test Invitation\nManaCost:0\nTypes:Instant\nA:SP$ RingTemptsYou | SpellDescription$ Text.\nOracle:Text.";
const BODY: &str = "Name:Test Candidate\nManaCost:0\nTypes:Creature Spirit\nPT:2/5\nOracle:Text.";
const SHROUD: &str =
    "Name:Test Concealed\nManaCost:0\nTypes:Creature Spirit\nPT:1/5\nK:Shroud\nOracle:Shroud";
const LARGE: &str =
    "Name:Test Heavy Guard\nManaCost:0\nTypes:Creature Warrior\nPT:3/5\nOracle:Text.";
const TAKE: &str = "Name:Test Claimant\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Farewell\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

const COPY: &str = "Name:Test Mirror Spirit\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                INVITE, BODY, SHROUD, LARGE, TAKE, BOUNCE, COPY, WATCH, CHOOSE, OTHER,
            ],
            &[],
        ),
        475,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &vec!["Test Invitation"; n]);
    sc
}

fn reload(s: &mut Script) {
    let h = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), h);
    s.st.check_invariants().unwrap();
}

fn tempt(s: &mut Script, n: usize) {
    for _ in 0..n {
        s.cast("Test Invitation").pay().pass_all();
    }
}

#[test]
fn cr_701_54_an_empty_battlefield_still_levels_one_public_emblem() {
    let mut sc = setup(5);
    sc.card(B, Battlefield, "Test Candidate");
    let mut s = Script::new(sc.build());
    for i in 1..=5 {
        tempt(&mut s, 1);
        reload(&mut s);
        let v = seat_view(&s.st, Seat::Spectator);
        let p = &v.players[A.index()];
        assert_eq!(p.ring.unwrap().times, i);
        assert_eq!(p.ring.unwrap().bearer, None);
        assert_eq!(p.emblems.len(), 1);
        assert_eq!(p.emblems[0].from, "The Ring");
        assert_eq!(p.emblems[0].text.len(), i.min(4) as usize);
        assert!(v.players[B.index()].ring.is_none());
    }
    assert_eq!(s.count(|ev| matches!(ev, Event::EmblemCreated { .. })), 1);
    assert_eq!(
        s.count(|ev| matches!(
            ev,
            Event::Tempted {
                player: A,
                bearer: None,
                ..
            }
        )),
        5
    );
}

#[test]
fn cr_701_54_mandatory_choice_can_repeat_or_change_and_never_targets() {
    let mut sc = setup(3);
    let one = sc.card(A, Battlefield, "Test Concealed");
    let two = sc.card(A, Battlefield, "Test Candidate");
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Battlefield, "Test Candidate");
    let mut s = Script::new(sc.build());
    for chosen in [one, one, two] {
        tempt(&mut s, 1);
        assert_eq!(s.kind(), ChoiceKind::ChooseRingBearer);
        assert_eq!(s.options().len(), 2);
        reload(&mut s);
        s.pick("bearer", |_, o| *o == OptionDesc::Card { card: chosen });
        assert_eq!(s.st.ring_bearer(A), Some(chosen));
        for id in [one, two] {
            let c = chars(&s.st, id);
            assert_eq!(c.supertypes.contains(&Supertype::Legendary), chosen == id);
            assert!(!c.has(Keyword::Skulk));
        }
    }
    assert_eq!(
        s.count(|ev| matches!(ev,Event::Tempted{bearer:Some(b),..} if *b==one)),
        2
    );
}

#[test]
fn control_or_zone_changes_end_only_the_designation() {
    for spell in ["Test Claimant", "Test Farewell"] {
        let mut sc = setup(2);
        let id = sc.card(A, Battlefield, "Test Candidate");
        sc.card(B, Hand, spell);
        let mut s = Script::new(sc.build());
        tempt(&mut s, 1);
        assert_eq!(s.st.ring_bearer(A), Some(id));
        s.pass().cast(spell).target_object(id).pay().pass_all();
        assert_eq!(s.st.player(A).ring.unwrap().bearer, None);
        assert_eq!(s.st.ring_bearer(B), None);
        if spell == "Test Claimant" {
            assert!(!chars(&s.st, id).supertypes.contains(&Supertype::Legendary));
        } else {
            assert!(s.find(A, Hand, "Test Candidate").is_some());
        }
        tempt(&mut s, 1);
        assert_eq!(s.st.player(A).ring.unwrap().times, 2);
        assert!(s.st.ring_bearer(A).is_none());
    }
}

fn attack(sc: Scenario, id: ObjectId, n: usize) -> Script {
    let mut s = Script::new(sc.build());
    tempt(&mut s, n);
    s.pass_all().pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,defender:B}if *attacker==id),
    );
    assert_eq!(s.st.stack.len(), usize::from(n >= 2));
    if n >= 2 {
        reload(&mut s);
        s.pass_all();
        if s.kind() == ChoiceKind::Discard {
            s.pick("discard", |_, _| true);
        }
    }
    assert_eq!(s.find(A, Graveyard, "Forest").is_some(), n >= 2);
    s.pass_all();
    s
}

fn finish_combat(s: &mut Script) {
    for _ in 0..75 {
        if s.st.turn.step == Step::EndOfCombat
            && s.st.stack.is_empty()
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            ChoiceKind::AssignCombatDamage => s.respond(Response::Allocate(vec![1, 1])),
            ChoiceKind::Priority => s.pass(),
            x => panic!("unexpected {x:?}"),
        };
    }
    panic!("missed end of combat");
}

#[test]
fn power_restriction_looting_and_damage_come_online_in_order() {
    for n in 1..=5 {
        let mut sc = setup(n);
        let id = sc.card(A, Battlefield, "Test Candidate");
        sc.card(B, Battlefield, "Test Heavy Guard");
        let mut s = attack(sc, id, n);
        assert_ne!(s.kind(), ChoiceKind::DeclareBlockers);
        finish_combat(&mut s);
        let loss = if n >= 4 { 3 } else { 0 };
        assert_eq!(s.st.player(A).life, 40);
        assert_eq!(s.st.player(B).life, 38 - loss);
        assert_eq!(s.st.player(C).life, 40 - loss);
    }
}

#[test]
fn each_legal_blocker_gets_its_own_delayed_trigger_starting_at_three() {
    for n in 2..=4 {
        let mut sc = setup(n);
        let id = sc.card(A, Battlefield, "Test Candidate");
        sc.card(B, Battlefield, "Test Heavy Guard");
        sc.cards(B, Battlefield, &["Test Concealed", "Test Candidate"]);
        let mut s = attack(sc, id, n);
        assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
        for _ in 0..2 {
            s.pick(
                "block",
                |_, o| matches!(o,OptionDesc::Block{attacker,..} if *attacker==id),
            );
        }
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), if n >= 3 { 2 } else { 0 });
        while !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert!(s.find(B, Battlefield, "Test Candidate").is_some());
        reload(&mut s);
        finish_combat(&mut s);
        for name in ["Test Concealed", "Test Candidate"] {
            assert_eq!(s.find(B, Graveyard, name).is_some(), n >= 3);
        }
        assert!(s.find(B, Battlefield, "Test Heavy Guard").is_some());
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.st.player(C).life, 40);
    }
}

#[test]
fn unsupported_parameters_never_silently_tempt_the_controller_once() {
    assert!(forge_test_blockers(INVITE).is_empty());
    for field in ["Defined$ Opponent", "Amount$ 2", "ValidTgts$ Creature"] {
        let modified = INVITE.replace("RingTemptsYou", &format!("RingTemptsYou | {field}"));
        assert!(!forge_test_blockers(&modified).is_empty(), "{field}");
    }
}

#[test]
fn cr_701_54_a_phased_bearer_retains_the_designation_if_no_other_creature_can_be_chosen() {
    use engine_core::actions::{GameAction, execute};
    let mut sc = setup(2);
    let id = sc.card(A, Battlefield, "Test Candidate");
    let mut s = Script::new(sc.build());
    tempt(&mut s, 1);
    execute(&mut s.st, GameAction::PhaseOut { objects: vec![id] });
    assert_eq!(s.st.ring_bearer(A), None);
    tempt(&mut s, 1);
    reload(&mut s);
    assert_eq!(
        s.count(|ev| matches!(
            ev,
            Event::Tempted {
                player: A,
                bearer: None,
                times: 2
            }
        )),
        1
    );
    assert_eq!(
        seat_view(&s.st, Seat::Spectator).players[0]
            .ring
            .unwrap()
            .bearer,
        None
    );
    execute(&mut s.st, GameAction::PhaseIn { objects: vec![id] });
    assert_eq!(s.st.ring_bearer(A), Some(id));
    assert!(chars(&s.st, id).supertypes.contains(&Supertype::Legendary));
}

#[test]
fn cr_701_54b_a_bearers_copy_is_neither_bearer_nor_legendary() {
    let mut sc = setup(1);
    let id = sc.card(A, Battlefield, "Test Candidate");
    sc.card(A, Hand, "Test Mirror Spirit");
    let mut s = Script::new(sc.build());
    tempt(&mut s, 1);
    s.cast("Test Mirror Spirit")
        .target_object(id)
        .pay()
        .pass_all();
    let copy = *s.st.zones.battlefield.iter().find(|&&o| o != id).unwrap();
    assert_eq!(s.st.ring_bearer(A), Some(id));
    assert!(chars(&s.st, id).supertypes.contains(&Supertype::Legendary));
    assert!(
        !chars(&s.st, copy)
            .supertypes
            .contains(&Supertype::Legendary)
    );
    assert_eq!(s.name(copy), "Test Candidate");
}

const WATCH: &str = "Name:Test Witness of Fate\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ RingTemptsYou | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const CHOOSE: &str = "Name:Test Witness of Choice\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ RingTemptsYou | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const OTHER: &str = "Name:Test Modest Witness\nManaCost:0\nTypes:Creature Spirit\nPT:2/3\n\
T:Mode$ RingTemptsYou | ValidCard$ Creature.YouCtrl+Other | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";

#[test]
fn cr_701_54d_a_temptation_without_a_creature_triggers_once_even_at_five() {
    let mut sc = setup(5);
    for p in [A, B] {
        sc.cards(
            p,
            Battlefield,
            &["Test Witness of Fate", "Test Witness of Choice"],
        );
    }
    sc.card(B, Battlefield, "Test Modest Witness");
    let mut s = Script::new(sc.build());
    for n in 1..=5 {
        tempt(&mut s, 1);
        assert_eq!(s.st.stack.len(), 1);
        reload(&mut s);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 40 + n);
        assert_eq!(s.st.player(B).life, 40);
    }
}

#[test]
fn repeated_choices_trigger_but_other_excludes_the_ability_source() {
    let mut sc = setup(3);
    sc.card(A, Battlefield, "Test Witness of Choice");
    let witness = sc.card(A, Battlefield, "Test Modest Witness");
    let candidate = sc.card(A, Battlefield, "Test Concealed");
    let mut s = Script::new(sc.build());
    for (chosen, total) in [(witness, 42), (candidate, 47), (candidate, 52)] {
        tempt(&mut s, 1);
        assert_eq!(s.kind(), ChoiceKind::ChooseRingBearer);
        assert_eq!(s.st.stack.len(), 1, "only the resolving spell");
        s.pick("bearer", |_, o| *o == OptionDesc::Card { card: chosen });
        if chosen == candidate {
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), if chosen == candidate { 2 } else { 1 });
        while !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, total);
    }
}

#[test]
fn automatic_choice_counts_and_unsupported_trigger_filters_fail_closed() {
    let mut sc = setup(1);
    sc.card(A, Battlefield, "Test Witness of Choice");
    sc.card(A, Battlefield, "Test Candidate");
    let mut s = Script::new(sc.build());
    tempt(&mut s, 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
    for filter in [
        "ValidPlayer$ Opponent",
        "ValidCard$ Creature",
        "ValidCard$ Creature.YouCtrl+Legendary",
        "ValidCard$ Creature.YouCtrl | ValidPlayer$ You",
        "ValidPlayer$ You | OncePerTurn$ Unknown",
    ] {
        let altered = WATCH.replace("ValidPlayer$ You", filter);
        assert!(!forge_test_blockers(&altered).is_empty(), "{filter}");
    }
}

#[test]
fn cr_308_2_a_subtype_is_not_a_creature_restriction() {
    const GIFT: &str = "Name:Test Echo of Fate\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ RingTemptsYou | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Bless | TriggerDescription$ Text.\n\
SVar:Bless:DB$ PutCounterAll | ValidCards$ Spirit.YouCtrl | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
    const SIGN: &str =
        "Name:Test Haunted Sign\nManaCost:0\nTypes:Kindred Artifact Spirit\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[INVITE, GIFT, SIGN, BODY], &[]),
        476,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Invitation");
    let source = sc.card(A, Battlefield, "Test Echo of Fate");
    let spirit = sc.card(A, Battlefield, "Test Candidate");
    let sign = sc.card(A, Battlefield, "Test Haunted Sign");
    let theirs = sc.card(B, Battlefield, "Test Haunted Sign");
    let mut s = Script::new(sc.build());
    tempt(&mut s, 1);
    s.pass_all();
    for (id, n) in [(source, 0), (spirit, 1), (sign, 1), (theirs, 0)] {
        assert_eq!(
            s.st.object(id)
                .counters_of(card_model::CounterKind::PlusOne),
            n
        );
    }
}

// D-1534. The token is the delayed subject. The source's designation
// is relevant when the delayed ability resolves, never at creation.
const CALLER: &str = r#"Name:Test Night Caller
ManaCost:3 B B
Types:Legendary Creature Wraith
PT:4/4
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Take | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Take:DB$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Exile | RememberChanged$ True | SubAbility$ Make
SVar:Make:DB$ CopyPermanent | Defined$ Remembered | TokenTapped$ True | TokenAttacking$ True | SetPower$ 3 | SetToughness$ 3 | SetColor$ Black | AtEOT$ Exile | AtEOTCondition$ Check | SetCreatureTypes$ Wraith | AddKeywords$ Menace | AtEOTDesc$ Text. | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Check:Count$Compare Bearer EQ0.1.0
SVar:Bearer:Count$Valid Card.Self+IsRingbearer
Oracle:Whenever this creature attacks, exile target creature card from your graveyard. Create a tapped and attacking token that's a copy of that card, except it's a 3/3 black Wraith with menace. At the beginning of the next end step, exile that token unless this creature is your Ring-bearer."#;
const DOUBLE: &str = "Name:Test Night Echo\nManaCost:2\nTypes:Enchantment\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
fn night(doubled: bool) -> (Script, ObjectId, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CALLER, BODY, BOUNCE, INVITE, DOUBLE], &[]),
        1534,
    );
    sc.turn(A, Step::BeginningOfCombat);
    let id = sc.card(A, Battlefield, "Test Night Caller");
    if doubled {
        sc.card(A, Battlefield, "Test Night Echo");
    }
    let model = sc.card(A, Graveyard, "Test Candidate");
    sc.card(B, Graveyard, "Test Candidate");
    sc.cards(
        A,
        Hand,
        &["Test Invitation", "Test Invitation", "Test Farewell"],
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("unless this creature is your Ring-bearer")
            && text.contains("Wraith")
            && text.contains("menace"),
        "{text}"
    );
    s.pass_all().pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,defender:B} if *attacker==id),
    );
    assert_eq!(s.options().len(), 1);
    s.target_object(model).pass_all();
    while matches!(s.kind(), ChoiceKind::ChooseDefender { .. }) {
        s.pick("defender", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
    }
    assert_eq!(s.st.delayed.len(), 1);
    let tokens = s.st.delayed[0].objects.clone();
    assert_eq!(tokens.len(), if doubled { 2 } else { 1 });
    for &token in &tokens {
        let c = chars(&s.st, token);
        assert!(s.st.object(token).is_token && s.st.object(token).tapped);
        assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
        assert!(c.has_subtype("Wraith") && !c.has_subtype("Spirit") && c.has(Keyword::Menace));
        assert_eq!(c.colors, [card_model::Color::Black]);
    }
    assert_eq!(
        s.st.combat.as_ref().unwrap().attackers.len(),
        tokens.len() + 1
    );
    finish_combat(&mut s);
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    (s, id, tokens)
}
#[test]
fn delayed_exile_uses_the_current_bearer_and_tracks_every_token_but_never_the_model() {
    for (double, choice) in [(false, 0), (true, 0), (true, 1), (false, 2), (false, 3)] {
        let (mut s, source, tokens) = night(double);
        if choice != 0 {
            tempt(&mut s, 1);
            let card = if choice == 2 { tokens[0] } else { source };
            s.pick("bearer", |_, o| *o == OptionDesc::Card { card });
            if choice == 3 {
                s.cast("Test Farewell").target_object(source).pass_all();
            }
        }
        reload(&mut s);
        s.pass_all();
        for token in tokens {
            assert_eq!(s.st.objects.contains_key(&token), choice == 1);
        }
        assert!(s.find(A, Exile, "Test Candidate").is_some());
        assert!(s.find(B, Graveyard, "Test Candidate").is_some());
        assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
    }
}
#[test]
fn reject_other_copy_expirations_or_bearer_checks() {
    assert!(
        forge_test_blockers(CALLER).is_empty(),
        "{:?}",
        forge_test_blockers(CALLER)
    );
    for (a, b) in [
        ("EQ0.1.0", "GT0.1.0"),
        ("IsRingbearer", "IsCommander"),
        ("AtEOT$ Exile", "AtEOT$ Sacrifice"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("Creature.YouOwn", "Creature.OppOwn"),
    ] {
        assert!(
            !forge_test_blockers(&CALLER.replace(a, b)).is_empty(),
            "{b}"
        );
    }
}

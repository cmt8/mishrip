//! D-201. Invented scripts. See docs/rules-notes/d201-phase-restrictions.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

fn clock(limit: &str) -> String {
    format!(
        "Name:Test Clock\nManaCost:0\nTypes:Artifact\nA:AB$ GainLife | Cost$ 1 | LifeAmount$ 3 | {limit} | ActivationLimit$ 1 | SpellDescription$ Text.\nOracle:Text."
    )
}
fn spell(limit: &str) -> String {
    format!(
        "Name:Test Surprise\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | {limit} | SpellDescription$ Text.\nOracle:Text."
    )
}
fn setup(cards: &[&str], active: PlayerId, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        617,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc.cards(A, Zone::Battlefield, &["Forest", "Forest"]);
    sc.turn(active, step);
    sc
}

fn can_activate(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn can_cast(s: &Script) -> bool {
    s.has(|s, o| matches!(o,OptionDesc::CastSpell{card} if s.name(*card)=="Test Surprise"))
}
fn table(limit: &str, active: PlayerId, step: Step) -> (Script, ObjectId) {
    let mut sc = setup(&[&clock(limit), &spell(limit)], active, step);
    sc.card(A, Zone::Hand, "Test Surprise");
    let id = sc.card(A, Zone::Battlefield, "Test Clock");
    let mut s = Script::new(sc.build());
    if active == B {
        s.pass();
    }
    assert_eq!(s.who(), A);
    (s, id)
}

#[test]
fn cr_506_8_matching_cast_and_activation_windows() {
    use Step::*;
    let combat = &[
        BeginningOfCombat,
        DeclareAttackers,
        DeclareBlockers,
        CombatDamage,
        EndOfCombat,
    ];
    let windows: &[(&str, &[Step])] = &[
        ("Upkeep", &[Upkeep]),
        ("End of Turn", &[End]),
        ("BeginCombat->EndCombat", combat),
        (
            "BeginCombat->Declare Attackers",
            &[BeginningOfCombat, DeclareAttackers],
        ),
        ("Declare Attackers", &[DeclareAttackers]),
        ("Declare Blockers", &[DeclareBlockers]),
        ("EndCombat", &[EndOfCombat]),
        (
            "Upkeep->BeginCombat | ActivationFirstCombat$ True",
            &[Upkeep, Draw, PrecombatMain, BeginningOfCombat],
        ),
        (
            "Upkeep->Declare Attackers | ActivationFirstCombat$ True",
            &[
                Upkeep,
                Draw,
                PrecombatMain,
                BeginningOfCombat,
                DeclareAttackers,
            ],
        ),
        (
            "Upkeep->Declare Blockers | ActivationFirstCombat$ True",
            &[
                Upkeep,
                Draw,
                PrecombatMain,
                BeginningOfCombat,
                DeclareAttackers,
                DeclareBlockers,
            ],
        ),
    ];
    for (window, allowed) in windows {
        for step in [
            Upkeep,
            Draw,
            PrecombatMain,
            BeginningOfCombat,
            DeclareAttackers,
            DeclareBlockers,
            CombatDamage,
            EndOfCombat,
            PostcombatMain,
            End,
        ] {
            let (s, id) = table(&format!("ActivationPhases$ {window}"), A, step);
            assert_eq!(
                can_activate(&s, id),
                allowed.contains(&step),
                "activation {window} at {step:?}"
            );
            assert_eq!(
                can_cast(&s),
                allowed.contains(&step),
                "cast {window} at {step:?}"
            );
        }
    }
}

#[test]
fn cr_602_5_turn_restrictions_allow_responses_and_keep_the_activation_limit() {
    for (limit, eligible) in [
        ("PlayerTurn$ True", A),
        ("PlayerTurn$ True | ActivationPhases$ Upkeep", A),
        ("OpponentTurn$ True | ActivationPhases$ Upkeep", B),
    ] {
        for active in [A, B] {
            let (mut s, id) = table(limit, active, Step::Upkeep);
            assert_eq!(can_activate(&s, id), active == eligible);
            assert_eq!(can_cast(&s), active == eligible);
            if active == eligible {
                let text = rules_text(s.st.card_def(id)).join(" ");
                assert!(text.contains("Activate only during"), "{text}");
                s.cast("Test Surprise").pay();
                assert!(can_activate(&s, id));
                s.activate("Test Clock").pay().pass_all().pass_all();
                assert_eq!(s.st.player(A).life, 45);
                if s.who() == B {
                    s.pass();
                }
                assert!(!can_activate(&s, id));
            }
        }
    }
}

#[test]
fn cr_506_8d_empty_declarations_close_first_combat_windows() {
    let signal = "Name:Test Signal\nManaCost:0\nTypes:Artifact\n\
        A:AB$ UntapAll | Cost$ 1 | ValidCards$ Creature.attacking | ActivationPhases$ BeginCombat->EndCombat | SubAbility$ More | SpellDescription$ Text.\n\
        SVar:More:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat\nOracle:Text.";
    let early = "ActivationPhases$ Upkeep->BeginCombat | ActivationFirstCombat$ True";
    let before_damage = "ActivationPhases$ Upkeep->Declare Blockers | ActivationFirstCombat$ True";
    let mut sc = setup(
        &[&clock(early), &spell(before_damage), signal],
        A,
        Step::PrecombatMain,
    );
    let id = sc.card(A, Zone::Battlefield, "Test Clock");
    let bell = sc.card(A, Zone::Battlefield, "Test Signal");
    sc.card(A, Zone::Hand, "Test Surprise");
    let mut s = Script::new(sc.build());
    assert!(!can_activate(&s, bell));
    s.pass_all();
    assert!(can_activate(&s, id) && can_activate(&s, bell));
    s.activate("Test Signal").pay().pass_all();
    assert_eq!(s.st.turn.phases.pending.len(), 1);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::DeclareAttackers);
    assert!(!can_activate(&s, id) && can_cast(&s));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::EndOfCombat);
    assert!(!can_cast(&s));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    assert!(can_activate(&s, bell));
    assert!(!can_cast(&s) && !can_activate(&s, id));
}

#[test]
fn cr_601_3_an_instant_cannot_ignore_its_restriction_even_under_a_free_cast() {
    let offer = "Name:Test Offer\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 1 | SubAbility$ Play | SpellDescription$ Text.\n\
        SVar:Play:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";
    for step in [Step::PrecombatMain, Step::BeginningOfCombat] {
        let mut sc = setup(
            &[offer, &spell("ActivationPhases$ BeginCombat->EndCombat")],
            A,
            step,
        );
        sc.cards(A, Zone::Hand, &["Test Offer", "Test Surprise"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Offer").pay().pass_all();
        assert_eq!(
            matches!(s.kind(), ChoiceKind::PlayNow { .. }),
            step == Step::BeginningOfCombat
        );
    }
}

#[test]
fn timing_is_a_restriction_not_permission_to_cast_a_sorcery_in_combat() {
    let slow =
        spell("ActivationPhases$ BeginCombat->EndCombat").replace("Types:Instant", "Types:Sorcery");
    for step in [Step::PrecombatMain, Step::BeginningOfCombat] {
        let mut sc = setup(&[&slow], A, step);
        sc.card(A, Zone::Hand, "Test Surprise");
        assert!(!can_cast(&Script::new(sc.build())));
    }
}

#[test]
fn reject_ambiguous_ranges_and_fields_outside_activations_or_spells() {
    let payment = "Name:Test Watch\nManaCost:0\nTypes:Artifact\n\
        T:Mode$ Phase | Phase$ Upkeep | TriggerZones$ Battlefield | ValidPlayer$ You | Execute$ Pay | TriggerDescription$ Text.\n\
        SVar:Pay:AB$ GainLife | Cost$ 1 | ActivationPhases$ Upkeep | LifeAmount$ 1\nOracle:Text.";
    for bad in [
        payment.to_string(),
        clock("ActivationPhases$ Upkeep->BeginCombat"),
        clock("ActivationPhases$ Upkeep->Declare Blockers | ActivationFirstCombat$ False"),
        spell("ActivationFirstCombat$ True"),
        spell("ActivationPhases$ Upkeep | ActivationFirstCombat$ True"),
        clock("ActivationPhases$ Upkeep | SorcerySpeed$ True"),
        clock("ActivationPhases$ Unknown"),
        spell("ActivationPhases$ Declare Blockers->EndCombat | ActivationAfterBlockers$ True"),
        spell("PlayerTurn$ True | OpponentTurn$ True"),
        spell("PlayerTurn$ False"),
        spell("SubAbility$ More").replace(
            "Oracle:",
            "SVar:More:DB$ GainLife | LifeAmount$ 2 | ActivationPhases$ Upkeep\nOracle:",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

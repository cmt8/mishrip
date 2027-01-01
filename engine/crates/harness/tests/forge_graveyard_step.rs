//! D-1231. Invented scripts. See docs/rules-notes/d1231-graveyard-step.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAMP: &str = "Name:Test Dawn Lamp\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Graveyard | OptionalDecider$ You | Execute$ Fetch | TriggerDescription$ Text.\n\
 SVar:Fetch:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Defined$ Self\n\
 Oracle:At the beginning of your upkeep, you may return this card from your graveyard to your hand.";
const WISP: &str = "Name:Test Ink Wisp\nManaCost:2 U\nTypes:Creature Spirit\nPT:0/3\n\
 T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Graveyard | CheckSVar$ N | SVarCompare$ GE1 | Execute$ Rise | TriggerDescription$ Text.\n\
 SVar:Rise:DB$ ChangeZone | Defined$ Self | Origin$ Graveyard | Destination$ Battlefield\n\
 SVar:N:Count$ThisTurnCast_Instant.YouCtrl,Sorcery.YouCtrl\n\
 Oracle:At the beginning of combat on your turn, if you cast an instant or sorcery spell this turn, return this card from your graveyard to the battlefield.";
const SOAP: &str = "Name:Test Wash\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | ValidTgts$ Card | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const MIST: &str = "Name:Test Bright Mist\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup(step: Step, player: PlayerId, card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, SOAP, MIST], &[]),
        1231,
    );
    for p in [A, B] {
        sc.library(p, "Island", 9);
    }
    sc.turn(player, step);
    sc
}

#[test]
fn the_owner_decides_on_resolution_after_upkeep_begins() {
    for accept in [true, false] {
        let mut sc = setup(Step::End, B, LAMP);
        let src = sc.card(A, Graveyard, "Test Dawn Lamp");
        sc.card(B, Graveyard, "Test Dawn Lamp");
        sc.card(A, Battlefield, "Test Dawn Lamp");
        sc.card(A, Exile, "Test Dawn Lamp");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(text.contains("At the beginning of your upkeep, you may return this card from your graveyard to your hand"),"{text}");
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..} if *source==src)),
            1
        );
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
        assert!(player_view(&s.st, B).decision.is_none());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let n = s.events.len();
        for game in [&mut s, &mut saved] {
            game.pick("decision", |_, o| {
                *o == if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            assert_eq!(game.find(A, Hand, "Test Dawn Lamp").is_some(), accept);
            assert_eq!(game.find(A, Graveyard, "Test Dawn Lamp").is_some(), !accept);
            assert!(game.find(B, Graveyard, "Test Dawn Lamp").is_some());
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn an_intervening_if_is_checked_before_the_trigger_and_a_departed_card_cannot_return() {
    for (cast, removed) in [(false, false), (true, false), (true, true)] {
        let mut sc = setup(Step::PrecombatMain, A, WISP);
        let src = sc.card(A, Graveyard, "Test Ink Wisp");
        sc.card(A, Hand, "Test Bright Mist");
        sc.card(A, Hand, "Test Wash");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("At the beginning of combat on your turn, if")
                && text.contains("return this card from your graveyard to the battlefield"),
            "{text}"
        );
        if cast {
            s.cast("Test Bright Mist").pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
        assert_eq!(s.st.stack.len(), usize::from(cast));
        if removed {
            s.cast("Test Wash").target_object(src).pass_all();
        }
        if cast {
            s.pass_all();
        }
        assert_eq!(
            s.find(A, Battlefield, "Test Ink Wisp").is_some(),
            cast && !removed
        );
        assert_eq!(s.find(A, Exile, "Test Ink Wisp").is_some(), removed);
    }
}

#[test]
fn a_paid_return_at_each_end_step_can_be_declined() {
    let paid = LAMP
        .replace("Phase$ Upkeep | ValidPlayer$ You", "Phase$ End of Turn")
        .replace("OptionalDecider$ You | ", "")
        .replace("DB$ ChangeZone", "AB$ ChangeZone | Cost$ U")
        .replace(
            "your upkeep, you may return",
            "each end step, you may pay {U}. If you do, return",
        );
    for pay in [true, false] {
        let mut sc = setup(Step::PostcombatMain, B, &paid);
        sc.card(A, Graveyard, "Test Dawn Lamp");
        let island = sc.card(A, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, A));
        s.pick("pay", |_, o| {
            *o == if pay {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        })
        .pay();
        assert_eq!(s.st.object(island).tapped, pay);
        assert_eq!(s.find(A, Hand, "Test Dawn Lamp").is_some(), pay);
    }
}

#[test]
fn reject_unbound_effects_other_zones_and_ambiguous_optionality() {
    for bad in [
        LAMP.replace("TriggerZones$ Graveyard", "TriggerZones$ Exile"),
        LAMP.replace("TriggerZones$ Graveyard", "TriggerZones$ Battlefield"),
        LAMP.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        LAMP.replace("OptionalDecider$ You | ", ""),
        LAMP.replace("Defined$ Self", "Defined$ Targeted"),
        LAMP.replace("Origin$ Graveyard", "Origin$ Hand"),
        LAMP.replace("Defined$ Self", "Defined$ Self | SubAbility$ Extra"),
        WISP.replace("return this card", "you may return this card"),
        WISP.replace(
            "Count$ThisTurnCast_Instant.YouCtrl,Sorcery.YouCtrl",
            "Count$Valid Land.YouCtrl",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

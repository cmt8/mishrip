//! D-968. See docs/rules-notes/d968-chosen-exile.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    events::{Event, Until},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Dune Scout";
const HEAL: &str = "Test Dune Rain";
const HIT: &str = "Test Dune Storm";
const SOURCE: &str = "Name:Test Dune Scout\nManaCost:1\nTypes:Creature Scout\nPT:2/2\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | ValidSource$ Card.OppCtrl | Execute$ Decide | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 T:Mode$ BecomesTarget | ValidTarget$ Card.Self | ValidSource$ Spell.OppCtrl | TriggerZones$ Battlefield | Execute$ Decide | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Decide:DB$ Charm | Choices$ Scorch,Find\n\
 SVar:Scorch:DB$ DamageAll | ValidPlayers$ Player.Opponent | NumDmg$ 2 | SpellDescription$ Text.\n\
 SVar:Find:DB$ Dig | Defined$ You | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Take | SpellDescription$ Text.\n\
 SVar:Take:DB$ ChooseCard | Mandatory$ True | Choices$ Card.IsRemembered | ChoiceZone$ Exile | Defined$ You | SubAbility$ Give\n\
 SVar:Give:DB$ Effect | RememberObjects$ ChosenCard | ForgetOnMoved$ Exile | StaticAbilities$ Permit | Duration$ UntilTheEndOfYourNextTurn | SubAbility$ Clear\n\
 SVar:Permit:Mode$ Continuous | MayPlay$ True | AffectedZone$ Exile | Affected$ Card.IsRemembered | Description$ Text.\n\
 SVar:Clear:DB$ Cleanup | ClearChosenCard$ True | ClearRemembered$ True\nOracle:Text.";
const RAIN: &str = "Name:Test Dune Rain\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const STORM: &str = "Name:Test Dune Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn base() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, RAIN, STORM], &[]),
        968,
    );
    sc.library(B, "Forest", 8);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Hand, HIT);
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn exile(s: &mut Script) {
    s.pass().cast(HIT).target(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    assert_eq!(s.who(), A);
    s.pick("take a card", |_, o| {
        matches!(o, OptionDesc::Mode { index: 1 })
    })
    .pass_all();
}
fn can_cast(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==id))
}
#[test]
fn cr_611_2a_only_the_chosen_card_is_available_through_next_turn() {
    let mut sc = base();
    sc.library(A, "Forest", 8);
    let old = sc.card(A, Exile, HEAL);
    sc.cards(A, Library, &[HEAL, "Island"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("attacks")
            && text.contains("target")
            && text.contains("next turn")
            && text.contains("choose one of those cards"),
        "{text}"
    );
    exile(&mut s);
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: A,
            zone: Exile
        }
    );
    assert_eq!(s.options().len(), 2);
    let chosen =
        s.st.zones
            .exile
            .iter()
            .copied()
            .find(|id| *id != old && s.name(*id) == HEAL)
            .unwrap();
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(hash, s.st.state_hash());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pick("take the instant", |_, o| {
            *o == OptionDesc::Card { card: chosen }
        });
        assert!(g.events.iter().any(|e|matches!(e,Event::MayPlay{player,cards,until:Until::EndOfYourNextTurn,..} if *player==A && cards==&[chosen])));
        g.pass_all();
        assert!(g.find(A, Graveyard, NAME).is_some());
        assert!(!g.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        let first = g.st.turn.turn_number;
        for _ in 0..130 {
            let elapsed = g.st.turn.turn_number - first;
            if g.who() == A {
                assert!(!can_cast(g, old));
                assert_eq!(can_cast(g, chosen), elapsed <= 2);
                if elapsed == 3 {
                    break;
                }
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
            g.pass();
        }
        assert_eq!(g.st.turn.turn_number, first + 3);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_305_2b_one_card_is_forced_and_a_land_still_requires_normal_timing() {
    let mut sc = base();
    sc.card(A, Library, "Island");
    sc.card(A, Hand, "Plains");
    let mut s = Script::new(sc.build());
    exile(&mut s);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let id = s.find(A, Exile, "Island").unwrap();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    s.pass_all();
    s.pick("play the chosen land", |_, o| {
        *o == OptionDesc::PlayLand { card: id }
    });
    assert!(s.find(A, Battlefield, "Island").is_some());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
}
#[test]
fn cr_508_1m_declaring_the_attack_triggers_the_other_mode() {
    let mut sc = base();
    sc.turn(A, Step::BeginningOfCombat);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    s.pick("scorch", |_, o| matches!(o, OptionDesc::Mode { index: 0 }))
        .pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn cr_603_2_targeting_your_own_source_does_not_trigger() {
    let mut sc = base();
    sc.card(A, Hand, HIT);
    let mut s = Script::new(sc.build());
    s.cast(HIT).target(NAME);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn require_the_linked_choice_and_paired_attack_filter() {
    for bad in [
        SOURCE.replace("Card.OppCtrl", "Card.YouCtrl"),
        SOURCE.replace("Spell.OppCtrl", "Spell.YouCtrl"),
        SOURCE.replace("Mandatory$ True", "Mandatory$ False"),
        SOURCE.replace("ChoiceZone$ Exile", "ChoiceZone$ Hand"),
        SOURCE.replace("UntilTheEndOfYourNextTurn", "UntilYourNextTurn"),
        SOURCE.replace("RememberObjects$ ChosenCard", "RememberObjects$ Remembered"),
        SOURCE.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
        SOURCE.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

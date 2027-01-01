//! D-2311. CR 113.6b, 603.4, 608.2a. See docs/rules-notes/d2311-command-triggers.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CHIEF: &str = "Test Quiet Chief";
const HEAL:&str="Name:Test Quiet Chief
ManaCost:1
Types:Legendary Creature Giant
PT:3/4
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Mend | TriggerDescription$ Text.
SVar:Mend:DB$ GainLife | LifeAmount$ 2
T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.
SVar:Gain:AB$ Draw | Cost$ 1 | NumCards$ 1 | SubAbility$ Hurt
SVar:Hurt:DB$ LoseLife | Defined$ Player.Opponent | LifeAmount$ 1
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Command | IsPresent$ Card.Self | PresentZone$ Command | Execute$ Mend | TriggerDescription$ Text.
Oracle:Test. At the beginning of your upkeep, if this card is in the command zone, you gain 2 life.";
const COPY:&str="Name:Test Quiet Chief
ManaCost:1
Types:Legendary Creature Human Wizard
PT:1/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Wizard.YouCtrl+!token+Other | TriggerZones$ Command | PresentZone$ Command | IsPresent$ Card.StrictlySelf | Execute$ Make | TriggerDescription$ Text.
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Wizard.YouCtrl+!token+Other | TriggerZones$ Battlefield | PresentZone$ Battlefield | IsPresent$ Card.StrictlySelf | Execute$ Make | Secondary$ True | TriggerDescription$ Text.
SVar:Make:AB$ CopyPermanent | Cost$ 1 | Defined$ TriggeredCardLKICopy | PumpKeywords$ Haste | AtEOT$ Exile
Oracle:Eminence — Whenever another nontoken Wizard you control enters, if this card is in the command zone or on the battlefield, you may pay {1}. If you do, copy it.";
const BOOST:&str="Name:Test Quiet Chief
ManaCost:1
Types:Legendary Creature Cat
PT:2/3
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | IsPresent$ Card.StrictlySelf | PresentZone$ Battlefield | Execute$ Grow | TriggerDescription$ Text.
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Command | IsPresent$ Card.StrictlySelf | PresentZone$ Command | Execute$ Grow | Secondary$ True
SVar:Grow:DB$ Pump | ValidTgts$ Creature.Cat+YouCtrl+Other | NumAtt$ +3 | NumDef$ +3
Oracle:Eminence — At the beginning of combat on your turn, if this card is in the command zone or on the battlefield, another target Cat you control gets +3/+3 until end of turn.";
const PET: &str = "Test Quiet Kitten";
const KIT: &str = "Name:Test Quiet Kitten\nManaCost:0\nTypes:Creature Cat Wizard\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test Quiet Rain\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, KIT, KILL], &[]),
        2311,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 5);
    }
    sc.card(A, Battlefield, "Island");
    sc.cards(A, Hand, &[PET, "Test Quiet Rain"]);
    sc
}
#[test]
fn first_upkeep_and_other_abilities_use_independent_zones() {
    for zone in [Command, Battlefield, Hand] {
        let mut sc = scene(HEAL);
        sc.turn(B, Step::End);
        let id = sc.commander(A, zone, CHIEF);
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(id))
                .join(" ")
                .contains("in the command zone")
        );
        s.pass_all();
        assert_eq!((s.st.turn.active, s.st.turn.step), (A, Step::Upkeep));
        assert_eq!(s.st.stack.len(), usize::from(zone != Hand));
        if zone == Hand {
            continue;
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, 42);
        assert_eq!(s.st.stack.len(), usize::from(zone == Battlefield));
        if zone == Battlefield {
            s.pass_all();
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        }
    }
}
#[test]
fn entry_triggers_once_in_either_zone_and_tokens_do_not_recur() {
    for zone in [Command, Battlefield, Hand] {
        let mut sc = scene(COPY);
        let id = sc.commander(A, zone, CHIEF);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert_eq!(text.matches("Eminence").count(), 1, "{text}");
        s.cast(PET).pass_all();
        assert_eq!(s.st.stack.len(), usize::from(zone != Hand));
        if zone == Hand {
            continue;
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("pay", |_, o| {
                matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
            })
            .pay();
            assert!(g.st.stack.is_empty());
            let token =
                g.st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .find(|&n| g.st.object(n).is_token)
                    .unwrap();
            assert!(chars(&g.st, token).has(Keyword::Haste));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn moving_to_command_does_not_save_the_previous_trigger() {
    let mut sc = scene(COPY);
    let id = sc.commander(A, Battlefield, CHIEF);
    let mut s = Script::new(sc.build());
    s.cast(PET)
        .pass_all()
        .cast("Test Quiet Rain")
        .target_object(id)
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    s.pick("return", |_, o| *o == OptionDesc::Accept);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_ne!(s.find(A, Command, CHIEF).unwrap(), id);
}
#[test]
fn beginning_of_combat_targets_another_creature() {
    for zone in [Command, Battlefield] {
        let mut sc = scene(BOOST);
        let id = sc.commander(A, zone, CHIEF);
        let pet = sc.card(A, Battlefield, PET);
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.options().len(), 1);
        s.target_object(pet).pass_all();
        assert_eq!(chars(&s.st, pet).power, Some(4));
        if zone == Battlefield {
            assert_eq!(chars(&s.st, id).power, Some(2));
        }
    }
}
#[test]
fn a_partial_pair_or_mismatched_zone_stays_blocked() {
    for bad in [
        COPY.replacen("!token+Other", "Other", 1),
        COPY.replace("Secondary$ True", "Secondary$ False"),
        COPY.replace("PresentZone$ Battlefield", "PresentZone$ Command"),
        BOOST.replace("Phase$ BeginCombat", "Phase$ End of Turn"),
        HEAL.replace("Card.Self", "Card"),
        HEAL.replace("PresentZone$ Command", "PresentZone$ Battlefield"),
        HEAL.replace("Card.Self", "Card.Self | NoResolvingCheck$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

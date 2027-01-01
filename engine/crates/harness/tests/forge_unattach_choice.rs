//! D-951. See docs/rules-notes/d951-unattach-choice.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield as Field, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Test Copper Lever";
const MOUSE: &str = "Test Ivory Mouse";
const STEEL: &str = "Test Scarlet Band";
const LEVER: &str = "Name:Test Copper Lever\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ AttackersDeclaredOneTarget | ValidAttackers$ Creature.YouCtrl+equipped | AttackedTarget$ Player | Execute$ Learn | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Learn:DB$ Draw\n\
 A:AB$ ChooseCard | Cost$ 1 | Defined$ You | Choices$ Creature.YouCtrl+equipped | ChoiceTitle$ Pick host | RememberChosen$ True | SubAbility$ Pick | SpellDescription$ Text.\n\
 SVar:Pick:DB$ ChooseCard | Defined$ You | Choices$ Equipment.AttachedTo Creature.IsRemembered | ChoiceTitle$ Pick gear | SubAbility$ Drop\n\
 SVar:Drop:DB$ Unattach | Defined$ ChosenCard | SubAbility$ Turn\n\
 SVar:Turn:DB$ Tap | Defined$ Remembered | ConditionDefined$ ChosenCard | ConditionPresent$ Equipment | ConditionCompare$ GE1 | SubAbility$ Shield\n\
 SVar:Shield:DB$ Pump | Defined$ Remembered | KW$ Indestructible | ConditionDefined$ ChosenCard | ConditionPresent$ Equipment | ConditionCompare$ GE1 | SubAbility$ Forget\n\
 SVar:Forget:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True\nOracle:Text.";
const BODY: &str =
    "Name:Test Ivory Mouse\nManaCost:1\nTypes:Creature Mouse\nPT:1/2\nK:Shroud\nOracle:Shroud.";
const BAND: &str =
    "Name:Test Scarlet Band\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Equip {1}.";
const AURA: &str = "Name:Test River Mask\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const BREAK: &str = "Name:Test Crackle\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn setup(step: Step) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LEVER, BODY, BAND, AURA, BREAK], &[]),
        951,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, step);
    let guide = sc.card(A, Field, GUIDE);
    sc.card(A, Field, "Forest");
    (sc, guide)
}
fn pair(sc: &mut Scenario, p: PlayerId, q: PlayerId) -> (ObjectId, ObjectId) {
    let host = sc.card(p, Field, MOUSE);
    let gear = sc.card(q, Field, STEEL);
    sc.attach(gear, host);
    (host, gear)
}
fn pick(s: &mut Script, id: ObjectId) {
    s.pick("card", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn cr_301_5d_only_the_creatures_controller_matters() {
    let (mut sc, source) = setup(Step::End);
    let (host, theirs) = pair(&mut sc, A, B);
    let ours = sc.card(A, Field, STEEL);
    let aura = sc.card(B, Field, "Test River Mask");
    sc.attach(ours, host);
    sc.attach(aura, host);
    let (other, _) = pair(&mut sc, A, A);
    pair(&mut sc, B, A);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("unattach an Equipment from a creature you control")
            && text.contains("it gains indestructible until end of turn"),
        "{text}"
    );
    s.activate(GUIDE).pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(theirs).attached_to, Some(host));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::UnattachEquipment { host: None });
    assert_eq!(s.options().len(), 2);
    assert!(s.options().contains(&OptionDesc::Card { card: other }));
    pick(&mut s, host);
    assert_eq!(s.kind(), ChoiceKind::UnattachEquipment { host: Some(host) });
    assert_eq!(s.options().len(), 2);
    assert!(s.options().contains(&OptionDesc::Card { card: ours }));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1])).is_err());
    assert_eq!(hash, s.st.state_hash());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        pick(g, theirs);
        assert_eq!(g.st.object(theirs).attached_to, None);
        assert_eq!(g.st.object(ours).attached_to, Some(host));
        assert_eq!(g.st.object(aura).attached_to, Some(host));
        assert_eq!(
            g.count(|e| matches!(e,Event::Unattached{object} if *object==theirs)),
            1
        );
        assert!(g.st.object(host).tapped);
        assert!(chars(&g.st, host).has(Keyword::Indestructible));
        assert!(!chars(&g.st, other).has(Keyword::Indestructible));
        g.pass_all();
        assert!(!chars(&g.st, host).has(Keyword::Indestructible));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_101_3_a_tapped_host_can_still_gain_the_keyword() {
    let (mut sc, _) = setup(Step::PrecombatMain);
    let (host, gear) = pair(&mut sc, A, A);
    sc.tapped(host);
    let mut s = Script::new(sc.build());
    s.activate(GUIDE).pay().pass_all();
    pick(&mut s, gear);
    assert!(chars(&s.st, host).has(Keyword::Indestructible));
}

#[test]
fn cr_608_2d_may_decline_or_lose_all_equipment_before_resolution() {
    for destroy in [true, false] {
        let (mut sc, _) = setup(Step::PrecombatMain);
        let (host, gear) = pair(&mut sc, A, B);
        sc.card(A, Hand, "Test Crackle");
        let mut s = Script::new(sc.build());
        s.activate(GUIDE).pay();
        if destroy {
            s.cast("Test Crackle").target_object(gear).pass_all();
        }
        s.pass_all();
        if !destroy {
            assert_eq!(s.kind(), ChoiceKind::UnattachEquipment { host: Some(host) });
            s.respond(Response::Pick(vec![]));
            assert_eq!(s.st.object(gear).attached_to, Some(host));
        }
        assert!(s.st.stack.is_empty());
        assert!(!s.st.object(host).tapped);
        assert!(!chars(&s.st, host).has(Keyword::Indestructible));
    }
}

#[test]
fn cr_508_equipped_attackers_against_one_player_trigger_just_once() {
    for armed in [true, false] {
        let (mut sc, _) = setup(Step::BeginningOfCombat);
        let attackers = [A, B].map(|p| {
            if armed {
                pair(&mut sc, A, p).0
            } else {
                sc.card(A, Field, MOUSE)
            }
        });
        let mut s = Script::new(sc.build());
        s.pass_all();
        for attacker in attackers {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            });
        }
        assert_eq!(s.st.stack.len(), usize::from(armed));
    }
}

#[test]
fn no_broader_choices_or_conditional_grants() {
    for card in [
        LEVER.replace("Pick gear", "Pick gear | Mandatory$ True"),
        LEVER.replace("Creature.IsRemembered", "Creature"),
        LEVER.replacen("ConditionCompare$ GE1", "ConditionCompare$ EQ0", 1),
        LEVER.replace("KW$ Indestructible", "KW$ Unknown"),
        LEVER.replace("DB$ Pump", "DB$ Pump | NumAtt$ 1"),
        LEVER.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

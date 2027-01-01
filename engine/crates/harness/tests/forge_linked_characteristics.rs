//! D-1200. See docs/rules-notes/d1200-linked-characteristics.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Brass Reflection";
const ELF: &str = "Test Rosewalker";
const WOLF: &str = "Test Brass Wolf";
const STAR: &str = "Test Copper Prince";
const MIRROR: &str = "Test Brass Echo";
const HOST: &str = "Name:Test Brass Reflection\nManaCost:0\nTypes:Artifact Creature Shapeshifter\nPT:1/4\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Bind | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Bind:DB$ ChangeZone | ValidTgts$ Creature.!token | Origin$ Battlefield | Destination$ Exile | Imprint$ True | Unimprint$ True | ImprintLast$ True\n\
 S:Mode$ Continuous | AffectedDefined$ Self | CheckSVar$ Link | SVarCompare$ EQ1 | AddType$ ImprintedCreatureType | SetPower$ Attack | SetToughness$ Defense | Description$ Text.\n\
 SVar:Attack:Imprinted$CardPower\nSVar:Defense:Imprinted$CardToughness\nSVar:Link:Count$ValidExile Creature.IsImprinted\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Execute$ Drop | Static$ True\n\
 T:Mode$ ChangesZone | ValidCard$ Card.IsImprinted | Origin$ Exile | Destination$ Any | Execute$ Drop | Static$ True\n\
 SVar:Drop:DB$ Cleanup | ClearImprinted$ True\nOracle:Text.";
const ROSE: &str =
    "Name:Test Rosewalker\nManaCost:3\nTypes:Creature Elf Scout\nPT:3/5\nK:Flying\nOracle:Text.";
const SMALL: &str = "Name:Test Brass Wolf\nManaCost:3\nTypes:Creature Wolf\nPT:2/1\nOracle:";
const EVERY: &str =
    "Name:Test Many\nManaCost:3\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Text.";
const CDA: &str = "Name:Test Copper Prince\nManaCost:3\nTypes:Creature Noble\nPT:*/*\n\
 S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ Crowd | SetToughness$ Crowd | Description$ Text.\n\
 SVar:Crowd:Count$Valid Creature.YouCtrl\nOracle:Text.";
const DOUBLE: &str = "Name:Test Brass Echo\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const LAND: &str = "Name:Test Live Soil\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Land.YouCtrl | Types$ Creature | Power$ 5 | Toughness$ 6 | SpellDescription$ Text.\nOracle:Target land you control becomes a creature.";
const KILL: &str = "Name:Test Brass Wither\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";
const GROW: &str = "Name:Test Brass Grow\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const ORB: &str = "Name:Test Brass Globe\nManaCost:0\nTypes:Artifact\nK:Flash\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ All | AddAllCreatureTypes$ True | Description$ Text.\nOracle:Flash";
const MUTE: &str = "Name:Test Brass Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                HOST, ROSE, SMALL, EVERY, CDA, DOUBLE, LAND, KILL, GROW, MUTE, ORB,
            ],
            &[],
        ),
        1200,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn enter(s: &mut Script, target: ObjectId) -> ObjectId {
    s.cast(NAME)
        .pass_all()
        .target_object(target)
        .pass_all()
        .pick("exile", |_, o| *o == OptionDesc::Accept);
    s.find(A, Battlefield, NAME).unwrap()
}
#[test]
fn cr_613_4b_and_613_6_add_types_set_base_stats_skip_abilities_and_apply_modifiers() {
    let mut sc = scene();
    let elf = sc.card(B, Battlefield, ELF);
    sc.counters(elf, CounterKind::PlusOne, 3);
    sc.cards(A, Hand, &["Test Brass Quiet", "Test Brass Grow"]);
    let mut s = Script::new(sc.build());
    let source = enter(&mut s, elf);
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("target nontoken creature")
            && text.contains("last creature card exiled")
            && text.contains("in addition"),
        "{text}"
    );
    let c = chars(&s.st, source);
    assert_eq!((c.power, c.toughness), (Some(3), Some(5)));
    assert!(c.has_subtype("Elf") && c.has_subtype("Scout") && c.has_subtype("Shapeshifter"));
    assert!(!c.has(Keyword::Flying));
    s.cast("Test Brass Grow").target_object(source).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Brass Quiet").target_object(source).pass_all();
        let c = chars(&g.st, source);
        assert!(c.abilities.is_empty());
        assert!(c.has_subtype("Elf"));
        assert_eq!((c.power, c.toughness), (Some(4), Some(6)));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_604_3_read_dynamic_stats_in_exile_from_the_owner_perspective() {
    let mut sc = scene();
    let prince = sc.card(B, Battlefield, STAR);
    let wolf = sc.card(B, Battlefield, WOLF);
    sc.card(B, Battlefield, ELF);
    sc.card(A, Hand, "Test Brass Wither");
    let mut s = Script::new(sc.build());
    let source = enter(&mut s, prince);
    assert_eq!(chars(&s.st, source).power, Some(2));
    s.cast("Test Brass Wither").target_object(wolf).pass_all();
    assert_eq!(chars(&s.st, source).toughness, Some(1));
}
#[test]
fn cr_607_3_copied_trigger_uses_last_creature_and_ignores_noncreatures_in_exile() {
    for animate in [false, true] {
        let mut sc = scene();
        let first = if animate {
            sc.card(A, Hand, "Test Live Soil");
            sc.card(A, Battlefield, "Forest")
        } else {
            sc.card(B, Battlefield, ELF)
        };
        let second = sc.card(B, Battlefield, WOLF);
        sc.card(A, Battlefield, MIRROR);
        let mut s = Script::new(sc.build());
        if animate {
            s.cast("Test Live Soil").target_object(first).pass_all();
        }
        s.cast(NAME).pass_all().target_object(first);
        let trigger = s.st.stack.last().unwrap().id;
        let source = s.find(A, Battlefield, NAME).unwrap();
        s.activate(MIRROR)
            .target_object(trigger)
            .pay()
            .pass_all()
            .target_object(second)
            .pass_all()
            .pick("copy", |_, o| *o == OptionDesc::Accept);
        assert!(chars(&s.st, source).has_subtype("Wolf"));
        s.pass_all()
            .pick("original", |_, o| *o == OptionDesc::Accept);
        let c = chars(&s.st, source);
        assert_eq!(s.st.zones.exile.len(), 2);
        assert_eq!(c.has_subtype("Wolf"), animate);
        assert_eq!(c.has_subtype("Elf"), !animate);
        assert_eq!(c.power, Some(if animate { 2 } else { 3 }));
    }
}
#[test]
fn cr_205_3d_changeling_supplies_types_only_and_decline_keeps_printed_stats() {
    for accept in [true, false] {
        let mut sc = scene();
        let only = sc.card(B, Battlefield, "Test Many");
        let token = sc.card(B, Battlefield, WOLF);
        sc.st.objects.get_mut(&token).unwrap().is_token = true;
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        assert!(!s.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(token)
            }));
        s.target_object(only).pass_all().pick("choose", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        let c = chars(&s.st, s.find(A, Battlefield, NAME).unwrap());
        assert_eq!(c.has_subtype("Elf"), accept);
        assert_eq!(c.power, Some(if accept { 2 } else { 1 }));
        assert!(!c.has(Keyword::Changeling));
    }
}
#[test]
fn cr_613_8a_a_later_zone_type_change_affects_the_linked_recipient() {
    let mut sc = scene();
    let wolf = sc.card(B, Battlefield, WOLF);
    sc.card(B, Hand, "Test Brass Globe");
    sc.card(A, Hand, "Test Brass Wither");
    let mut s = Script::new(sc.build());
    let source = enter(&mut s, wolf);
    assert!(!chars(&s.st, source).has_subtype("Elf"));
    s.pass().cast("Test Brass Globe").pass_all();
    let donor = s.find(B, Exile, WOLF).unwrap();
    assert!(chars(&s.st, donor).has_subtype("Elf"));
    assert!(chars(&s.st, source).has_subtype("Elf"));
    s.cast("Test Brass Wither")
        .target("Test Brass Globe")
        .pass_all();
    assert!(!chars(&s.st, source).has_subtype("Elf"));
    assert!(chars(&s.st, source).has_subtype("Wolf"));
}
#[test]
fn refuse_mismatched_stat_link_cleanup_or_target() {
    for bad in [
        HOST.replace("Imprinted$CardToughness", "Imprinted$CardPower"),
        HOST.replace("ImprintLast$ True", "ImprintLast$ False"),
        HOST.replace("Creature.!token", "Creature"),
        HOST.replace("SVarCompare$ EQ1", "SVarCompare$ EQ0"),
        HOST.replace("ClearImprinted$ True", "ClearImprinted$ False"),
        HOST.replace("AffectedDefined$ Self", "AffectedDefined$ Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

//! D-541. See docs/rules-notes/d541-reconfigure.md.
use card_model::{AbilityDef, Body, CardType, CounterKind, Effect, Mode, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Lantern Fox";
const HOST: &str = "Test Rider";
const FOX:&str="Name:Test Lantern Fox
ManaCost:U
Types:Artifact Creature Equipment Fox
PT:1/2
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.
S:Mode$ Continuous | IsPresent$ Card.Self+AttachedTo Creature | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayPlay$ True | Description$ Text.
S:Mode$ Continuous | AffectedDefined$ Equipped | AddPower$ 1 | AddToughness$ 1 | Description$ Text.
K:Reconfigure:0
Oracle:Reconfigure {0}";
const RIDER:&str="Name:Test Rider
ManaCost:U
Types:Creature Human
PT:2/2
A:AB$ Attach | Cost$ 0 | ValidTgts$ Equipment.YouCtrl | Object$ Targeted | Defined$ Self | SorcerySpeed$ True | SpellDescription$ Text.
Oracle:{0}: Attach target Equipment you control to this creature.";
const OTHER: &str =
    "Name:Test Iron Bird\nManaCost:1\nTypes:Artifact Creature Equipment Bird\nPT:1/2\nOracle:";
const KILL: &str = "Name:Test Dash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BLANK: &str = "Name:Test Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Artifact | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const AWAKEN: &str = "Name:Test Wake\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Artifact | Types$ Creature | Power$ 3 | Toughness$ 3 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, RIDER, OTHER, KILL, BLANK, AWAKEN], &[]),
        541,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Dash", "Test Quiet"]);
    sc
}
fn available(s: &Script, id: ObjectId, attach: bool) -> bool {
    s.has(|s, o| activation(s, o, id, attach))
}
fn activation(s: &Script, o: &OptionDesc, id: ObjectId, attach: bool) -> bool {
    matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && matches!(s.st.catalog.ability(*ability),AbilityDef::Activated{
        equip:false,body:Body::Effect(Mode{effect:Effect::Reconfigure{target},..}),..
    } if target.is_some()==attach))
}
fn land(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. }))
}
#[test]
fn cr_702_151a_distinct_activations_keep_the_host_and_top_permission_through_reload() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, NAME);
    let host = sc.card(A, Battlefield, HOST);
    sc.card(B, Battlefield, HOST);
    sc.counters(fox, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(fox)).join(" ");
    assert!(
        text.contains("attached to a creature")
            && text.contains("Reconfigure")
            && text.contains("Unattach"),
        "{text}"
    );
    assert!(available(&s, fox, true) && !available(&s, fox, false));
    assert!(!land(&s));
    s.activate(NAME);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(host)
        }]
    );
    s.target_object(host).pay().pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        assert_eq!(g.st.object(fox).attached_to, Some(host));
        let c = chars(&g.st, fox);
        assert!(
            !c.is(CardType::Creature)
                && c.is(CardType::Artifact)
                && c.has_subtype("Equipment")
                && !c.has_subtype("Fox")
        );
        assert_eq!(chars(&g.st, host).power, Some(3));
        assert!(available(g, fox, false) && available(g, fox, true));
        assert!(land(g));
        g.pick("unattach", |s, o| activation(s, o, fox, false))
            .pay()
            .pass_all();
        assert!(!land(g));
        let c = chars(&g.st, fox);
        assert!(c.is(CardType::Creature) && c.has_subtype("Fox"));
        assert_eq!(c.power, Some(2));
        assert_eq!(g.st.object(fox).attached_to, None);
        assert!(!available(g, fox, false));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_301_5c_another_attach_effect_uses_reconfigure_and_sba_restores_the_creature() {
    for (name, works) in [(NAME, true), ("Test Iron Bird", false)] {
        let mut sc = scene();
        let fox = sc.card(A, Battlefield, name);
        let host = sc.card(A, Battlefield, HOST);
        let mut s = Script::new(sc.build());
        s.activate(HOST).target_object(fox).pay().pass_all();
        assert_eq!(s.st.object(fox).attached_to, works.then_some(host));
        assert_eq!(chars(&s.st, fox).is(CardType::Creature), !works);
        s.cast("Test Dash").target_object(host).pay().pass_all();
        assert_eq!(s.st.object(fox).attached_to, None);
        assert!(chars(&s.st, fox).is(CardType::Creature));
        assert!(!land(&s));
    }
}
#[test]
fn cr_702_151b_losing_abilities_after_attachment_does_not_end_the_effect() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, NAME);
    let host = sc.card(A, Battlefield, HOST);
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(host).pay().pass_all();
    s.cast("Test Quiet").target_object(fox).pay().pass_all();
    assert_eq!(s.st.object(fox).attached_to, Some(host));
    assert!(!chars(&s.st, fox).is(CardType::Creature));
    assert!(!available(&s, fox, false));
    assert!(!land(&s));
    s.cast("Test Dash").target_object(host).pay().pass_all();
    assert!(chars(&s.st, fox).is(CardType::Creature));
}
#[test]
fn cr_701_3b_moving_to_another_creature_starts_a_new_duration_only_once() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, NAME);
    let hosts = sc.cards(A, Battlefield, &[HOST, HOST]);
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(hosts[0]).pay().pass_all();
    let first = s.st.object(fox).timestamp;
    for (i, id) in hosts.into_iter().enumerate() {
        s.pick("attach", |s, o| activation(s, o, fox, true))
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(s.st.object(fox).attached_to, Some(id));
        assert_eq!(s.st.object(fox).timestamp == first, i == 0);
        assert_eq!(s.st.continuous.len(), 1);
    }
    s.pick("unattach", |s, o| activation(s, o, fox, false))
        .pay()
        .pass_all();
    assert!(s.st.continuous.is_empty());
    assert!(chars(&s.st, fox).is(CardType::Creature));
}
#[test]
fn cr_702_151a_only_during_a_main_phase_with_a_legal_target() {
    for main in [false, true] {
        let mut sc = scene();
        let fox = sc.card(A, Battlefield, NAME);
        sc.card(B, Battlefield, HOST);
        if !main {
            sc.card(A, Battlefield, HOST);
            sc.turn(A, Step::Upkeep);
        }
        let s = Script::new(sc.build());
        assert!(!available(&s, fox, true) && !available(&s, fox, false));
    }
}
#[test]
fn cr_704_5p_a_later_animation_detaches_even_an_equipment_with_reconfigure() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, NAME);
    let host = sc.card(A, Battlefield, HOST);
    sc.card(A, Hand, "Test Wake");
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(host).pay().pass_all();
    s.cast("Test Wake").target_object(fox).pay().pass_all();
    assert_eq!(s.st.object(fox).attached_to, None);
    assert_eq!(chars(&s.st, fox).power, Some(3));
    assert_eq!(chars(&s.st, host).power, Some(2));
    assert!(!land(&s));
}
#[test]
fn reject_extra_costs_malformed_keywords_and_other_hosts() {
    for bad in [
        FOX.replace("Reconfigure:0", "Reconfigure:1:PayEnergy<2>"),
        FOX.replace("Reconfigure:0", "Reconfigure:X"),
        FOX.replace("Reconfigure:0", "Reconfigure:2"),
        FOX.replace("K:Reconfigure", "A:AB$ Tap | Cost$ 2 | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\nK:Reconfigure"),
        FOX.replace("Reconfigure:0", "Reconfigure:no cost"),
        FOX.replace("Equipment Fox", "Fox"),
        FOX.replace("AttachedTo Creature", "AttachedTo Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

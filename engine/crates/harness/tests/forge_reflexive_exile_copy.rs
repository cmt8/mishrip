//! D-2128. Only creature cards among a particular reflexive trigger's exile identities.
use card_model::{CardType, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Stone Echoes";
const SPELL: &str = "Name:Test Stone Echoes\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZoneAll | ChangeType$ Card.OppOwn | Origin$ Graveyard | Destination$ Exile | RememberChanged$ True | SubAbility$ Reward | SpellDescription$ Text.\n\
SVar:Reward:DB$ ImmediateTrigger | RememberObjects$ Remembered | Execute$ Shape | SubAbility$ Clear | TriggerDescription$ Text.\n\
SVar:Shape:DB$ CopyPermanent | ValidTgts$ Creature.IsTriggerRemembered | TgtZone$ Exile | TargetMin$ 0 | TargetMax$ 1 | AddTypes$ Artifact | RemoveCardTypes$ True\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile cards. When you do, choose up to one target creature card exiled this way.";
const SHIP: &str = "Name:Test Aerial Ship\nManaCost:3 G\nTypes:Snow Artifact Creature Vehicle Construct\nPT:4/3\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Gift | TriggerDescription$ Text.\n\
SVar:Gift:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const CAT: &str = "Name:Test Fog Cat\nManaCost:1\nTypes:Legendary Creature Cat\nPT:1/1\nOracle:";
const STOP: &str = "Name:Test Close\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 70 | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Copy Sound\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated,Triggered,Instant,Sorcery | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target activated or triggered ability or instant or sorcery spell. You may choose new targets for the copy.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, SHIP, CAT, STOP, MIRROR], &[]),
        2128,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &[NAME, "Test Copy Sound", "Test Close"]);
    sc
}
fn tokens(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.st.object(id).is_token)
        .count()
}
#[test]
fn cr_603_12_only_eligible_exile_identities_and_ordinary_artifact_entry() {
    let mut sc = setup();
    let own = sc.card(A, Graveyard, "Test Fog Cat");
    let old = sc.card(A, Exile, "Test Fog Cat");
    sc.card(B, Graveyard, "Test Aerial Ship");
    sc.cards(C, Graveyard, &["Test Fog Cat", "Island"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("When you do")
            && text.contains("up to one target creature card exiled this way")
            && text.contains("artifact"),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.st.objects.contains_key(&own));
    let ship = s.find(B, Exile, "Test Aerial Ship").unwrap();
    let cat = s.find(C, Exile, "Test Fog Cat").unwrap();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 2);
    for card in [ship, cat, old] {
        assert_eq!(
            s.options().contains(&OptionDesc::Target {
                target: Target::Object(card)
            }),
            card != old
        );
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(ship);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].remembered.len(), 3);
        assert_eq!(tokens(g), 0);
        g.pass_all();
        assert_eq!(tokens(g), 1);
        let c = chars(&g.st, g.st.zones.battlefield[0]);
        assert_eq!(c.name, "Test Aerial Ship");
        assert!(c.supertypes.contains(&Supertype::Snow));
        assert_eq!(c.card_types, [CardType::Artifact]);
        assert!(c.has_subtype("Vehicle") && !c.has_subtype("Construct"));
        assert_eq!((c.power, c.toughness), (None, None));
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
        assert!(g.st.zones.exile.contains(&ship));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_603_12_empty_graveyards_noncreature_only_and_declined_target_are_distinct() {
    for name in [None, Some("Island"), Some("Test Fog Cat")] {
        let mut sc = setup();
        if let Some(n) = name {
            sc.card(C, Graveyard, n);
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        if name == Some("Test Fog Cat") {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.st.stack.len(), usize::from(name.is_some()));
        if name.is_some() {
            s.pass_all();
        }
        assert_eq!(tokens(&s), 0);
    }
}
#[test]
fn cr_903_9a_a_commander_can_leave_before_the_trigger_is_stacked() {
    let mut sc = setup();
    sc.commander(C, Graveyard, "Test Fog Cat");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    s.pick("command", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(C, Command, "Test Fog Cat").is_some());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(tokens(&s), 0);
}
#[test]
fn cr_608_2b_an_exiled_card_that_left_before_resolution_cannot_be_copied() {
    let mut sc = setup();
    sc.card(B, Graveyard, "Test Fog Cat");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    s.target("Test Fog Cat")
        .cast("Test Close")
        .target_player(B)
        .pass_all();
    assert!(s.st.player(B).has_lost);
    s.pass_all();
    assert_eq!(tokens(&s), 0);
}
#[test]
fn cr_707_10_retarget_the_copy_only_among_this_exile_group() {
    let mut sc = setup();
    let old = sc.card(A, Exile, "Test Fog Cat");
    sc.card(B, Graveyard, "Test Aerial Ship");
    sc.card(C, Graveyard, "Test Fog Cat");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let ship = s.find(B, Exile, "Test Aerial Ship").unwrap();
    let cat = s.find(C, Exile, "Test Fog Cat").unwrap();
    s.target_object(ship);
    let ability = s.st.stack[0].id;
    s.cast("Test Copy Sound").target_object(ability).pass_all();
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Object(old)
    }));
    s.target_object(cat).pass_all();
    assert_eq!(tokens(&s), 1);
    assert_eq!(chars(&s.st, s.st.zones.battlefield[0]).name, "Test Fog Cat");
    s.pass_all().pass_all();
    assert_eq!(tokens(&s), 2);
}
#[test]
fn require_exile_memory_and_the_complete_copy_exception() {
    for bad in [
        SPELL.replace("TgtZone$ Exile", "TgtZone$ Graveyard"),
        SPELL.replace("RememberObjects$ Remembered", "RememberObjects$ Targeted"),
        SPELL.replace("TargetMax$ 1", "TargetMax$ 2"),
        SPELL.replace("RemoveCardTypes$ True", "RemoveCardTypes$ False"),
        SPELL.replace("Creature.IsTriggerRemembered", "Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

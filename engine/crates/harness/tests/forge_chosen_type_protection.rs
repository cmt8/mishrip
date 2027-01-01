//! D-1015. One entry choice supplies protection for two sets of recipients.
use card_model::{CardType, Chosen, Keyword, NontraditionalType, Quality, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, players::protections,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ash Guard";
const WARD:&str="Name:Test Ash Guard
ManaCost:0
Types:Creature Cat
PT:3/5
K:ETBReplacement:Other:Declare
SVar:Declare:DB$ ChooseType | Defined$ You | Type$ Card | SpellDescription$ Text.
S:Mode$ Continuous | Affected$ You,Creature.YouCtrl | AddKeyword$ Protection:ChosenType | Description$ Text.
A:AB$ GainControl | Cost$ 0 | Defined$ Self | ValidTgts$ Opponent | SpellDescription$ Text.
Oracle:As this creature enters, choose a card type. Target opponent gains control of this creature.";
const FRIEND: &str = "Name:Test Pale Ox\nManaCost:1\nTypes:Artifact Creature Ox\nPT:1/3\nOracle:";
const BOLT: &str = "Name:Test Copper Bolt\nManaCost:0\nTypes:Kindred Instant Ox\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STORM: &str = "Name:Test Dust Storm\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidCards$ Creature | ValidPlayers$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WEB: &str = "Name:Test Soft Web\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const LOOK:&str="Name:Test Gather Shells
ManaCost:0
Types:Sorcery
A:SP$ ChooseType | Type$ Card | Defined$ You | SubAbility$ Find | SpellDescription$ Text.
SVar:Find:DB$ Dig | DigNum$ 2 | Reveal$ True | ChangeNum$ All | ChangeValid$ Card.ChosenType | DestinationZone2$ Graveyard
Oracle:Choose a card type. Reveal the top two cards of your library. Put all cards of the chosen type revealed this way into your hand and the rest into your graveyard.";
fn scene(ward: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ward, FRIEND, BOLT, STORM, WEB, LOOK], &[]),
        1015,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Copper Bolt",
            "Test Dust Storm",
            "Test Gather Shells",
        ],
    );
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn choose(s: &mut Script, kind: CardType) {
    s.pick("card type", |_, o| o == &OptionDesc::CardType { kind });
}
#[test]
fn cr_205_2_all_fifteen_types_are_public_and_replayable_before_entry() {
    let mut s = Script::new(scene(WARD).build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("choose a card type")
            && text.matches("protection from the chosen card type").count() == 2,
        "{text}"
    );
    s.cast(NAME).pass_all();
    assert!(s.find(A, Battlefield, NAME).is_none());
    assert_eq!(s.options().len(), 15);
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::NontraditionalType { .. }))
            .count(),
        6
    );
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pick("plane", |_, o| {
            matches!(
                o,
                OptionDesc::NontraditionalType {
                    kind: NontraditionalType::Plane
                }
            )
        });
        let guard = g.find(A, Battlefield, NAME).unwrap();
        assert_eq!(
            g.st.object(guard).chosen,
            [Chosen::NontraditionalType(NontraditionalType::Plane)]
        );
        let q = Quality::NontraditionalType(NontraditionalType::Plane);
        assert_eq!(protections(&g.st, A), [q]);
        assert!(chars(&g.st, guard).has(Keyword::Protection(q)));
        g.cast("Test Copper Bolt").target_object(guard).pass_all();
        assert_eq!(g.st.object(guard).damage_marked, 2);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn protection_applies_to_your_own_spell_and_uses_all_its_types() {
    for ty in [CardType::Kindred, CardType::Instant, CardType::Artifact] {
        let mut sc = scene(WARD);
        let own = sc.card(A, Battlefield, "Test Pale Ox");
        let theirs = sc.card(B, Battlefield, "Test Pale Ox");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        choose(&mut s, ty);
        let guard = s.find(A, Battlefield, NAME).unwrap();
        s.cast("Test Copper Bolt");
        for t in [
            Target::Object(own),
            Target::Object(guard),
            Target::Player(A),
        ] {
            assert_eq!(
                s.has(|_, o| o == &OptionDesc::Target { target: t }),
                ty == CardType::Artifact
            );
        }
        for t in [Target::Object(theirs), Target::Player(B)] {
            assert!(s.has(|_, o| o == &OptionDesc::Target { target: t }));
        }
    }
}
#[test]
fn changing_control_moves_the_protections_and_prevents_only_matching_damage() {
    let mut sc = scene(WARD);
    let own = sc.card(A, Battlefield, "Test Pale Ox");
    let theirs = sc.card(B, Battlefield, "Test Pale Ox");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    choose(&mut s, CardType::Instant);
    let guard = s.find(A, Battlefield, NAME).unwrap();
    s.activate(NAME).target_player(B).pass_all();
    assert!(protections(&s.st, A).is_empty());
    assert_eq!(
        protections(&s.st, B),
        [Quality::CardType(CardType::Instant)]
    );
    s.cast("Test Dust Storm").pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (39, 40));
    assert_eq!(s.st.object(own).damage_marked, 1);
    assert_eq!(s.st.object(theirs).damage_marked, 0);
    assert_eq!(s.st.object(guard).damage_marked, 0);
}
#[test]
fn protection_removes_an_existing_aura_and_does_not_expand_listed_options() {
    let restricted = WARD.replace(
        "Type$ Card",
        "Type$ Card | ValidTypes$ Enchantment,Artifact",
    );
    let mut sc = scene(&restricted);
    let ox = sc.card(A, Battlefield, "Test Pale Ox");
    let web = sc.card(B, Battlefield, "Test Soft Web");
    sc.attach(web, ox);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.options().len(), 2);
    choose(&mut s, CardType::Enchantment);
    assert!(s.find(B, Graveyard, "Test Soft Web").is_some());
}
#[test]
fn a_spell_can_choose_an_absent_card_type_without_matching_any_revealed_card() {
    let mut s = Script::new(scene(WARD).build());
    s.cast("Test Gather Shells").pass_all();
    assert_eq!(s.options().len(), 15);
    s.pick("dungeon", |_, o| {
        matches!(
            o,
            OptionDesc::NontraditionalType {
                kind: NontraditionalType::Dungeon
            }
        )
    });
    assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
    s.respond(Response::Order(vec![1, 0]));
    assert!(s.find(A, Hand, "Forest").is_none());
    assert_eq!(s.st.zones.graveyards[A.index()].len(), 3);
}
#[test]
fn malformed_or_unlinked_protection_stays_blocked() {
    for bad in [
        WARD.replace("K:ETBReplacement:Other:Declare\n", ""),
        WARD.replace("Type$ Card", "Type$ Creature"),
        WARD.replace("Type$ Card", "Type$ Card | InvalidTypes$ Fish"),
        WARD.replace("Protection:ChosenType", "Protection:ChosenType:Unsupported"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
